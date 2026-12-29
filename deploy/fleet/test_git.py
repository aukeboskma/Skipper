"""The git server and the copy of the configuration. Run with: python3 deploy/fleet/test_git.py

The copy is tested with real git, and with rows instead of a database."""

import contextlib
import io
import json
import re
import shutil
import subprocess
import sys
import tempfile
import time
import unittest
from argparse import Namespace
from pathlib import Path
from unittest import mock

sys.dont_write_bytecode = True
from test_fleet import fleet, node  # noqa: E402

sys.modules.setdefault("fleet", fleet)  # as when it runs by itself
import skipper_git as server  # noqa: E402
import skipper_git_copy as copy  # noqa: E402
import skipper_mirror  # noqa: E402

HERE = Path(__file__).resolve().parent
VMS = {"conf-1": "conf", "git-1": "git", "plc-1a": "plc", "hist-1": "hist"}


class Server(unittest.TestCase):
    def setUp(self):
        self.fleet = {"db_password": "x", "user": {"name": "u", "hash": "h"},
                      "vms": {n: {"role": r, "address": f"192.0.2.{i}"} for i, (n, r) in enumerate(VMS.items(), 1)}}  # fmt: skip

    def test_the_list(self):
        fleet.check_list(self.fleet)
        self.assertTrue(server.ensure(self.fleet))
        self.assertFalse(server.ensure(self.fleet), "the password stays")
        self.assertEqual(fleet.node_settings(self.fleet, "git-1")["git"], self.fleet["git"])
        self.assertNotIn("git", fleet.node_settings(self.fleet, "plc-1a"))
        self.assertIn("192.0.2.2", fleet.node_settings(self.fleet, "conf-1")["allow"])
        self.fleet["vms"]["git-2"] = {"role": "git", "address": "192.0.2.9"}
        with self.assertRaises(fleet.Failed):
            fleet.check_list(self.fleet)

    def test_settings_of_forgejo(self):
        keys = {"secret": "S1", "internal": "I1", "lfs": "L1", "oauth": "O1"}
        text = server.app_ini(node, {"address": "192.0.2.2"}, keys)
        for line in ("INSTALL_LOCK = true", "DISABLE_REGISTRATION = true", "REQUIRE_SIGNIN_VIEW = true", "SECRET_KEY = S1", "ROOT_URL = https://192.0.2.2/"):
            self.assertIn(f"\n{line}\n", text)

    def test_the_update_server_has_the_same_version(self):
        v = server.VERSION
        self.assertEqual(skipper_mirror.GIT_PARTS[0][1], f"forgejo/v{v}/forgejo-{v}-linux-amd64.asc")
        conf = (HERE.parent / "update-server/nginx.conf").read_text()
        self.assertIn(server.KEYS.removeprefix("https://keys.openpgp.org"), conf)
        allowed = re.search(r'location ~ "\^/forgejo/(.*)\$" \{', conf)[1]
        for name in (f"v{v}/forgejo-{v}-linux-amd64", f"v{v}/forgejo-{v}-linux-arm64.asc"):
            self.assertTrue(re.fullmatch(allowed, name), name)

    @unittest.skipUnless(shutil.which("gpg") and shutil.which("gpgv"), "gpg is not installed")
    def test_only_a_file_with_the_right_signature(self):
        with tempfile.TemporaryDirectory() as d:
            d = Path(d)
            gpg = lambda *a: subprocess.run(["gpg", "--homedir", str(d), "--batch", "--yes", *a], check=True, capture_output=True, text=True).stdout  # noqa: E731
            gpg("--passphrase", "", "--quick-gen-key", "Test <t@example.invalid>", "ed25519", "sign")
            own = next(x.split(":")[9] for x in gpg("--list-keys", "--with-colons").splitlines() if x.startswith("fpr"))
            (d / "f").write_text("program")
            (d / "key.asc").write_text(gpg("--armor", "--export"))
            gpg("-o", str(d / "sig"), "--armor", "--detach-sign", str(d / "f"))
            server.verify(node, d / "f", d / "sig", d / "key.asc", own)
            with self.assertRaises(node.Failed):  # signed well, but by somebody else
                server.verify(node, d / "f", d / "sig", d / "key.asc")
            (d / "f").write_text("another program")
            with self.assertRaises(node.Failed):
                server.verify(node, d / "f", d / "sig", d / "key.asc", own)
            subprocess.run(["gpgconf", "--homedir", str(d), "--kill", "all"], capture_output=True)

    def test_a_fault_that_lasts_is_shown(self):
        with tempfile.TemporaryDirectory() as d, mock.patch.object(server, "COPY_STATUS", Path(d) / "s"):
            self.assertIsNone(server.copy_problem())
            for error, since, shown in ((None, 0, None), ("away", time.time(), None), ("away", time.time() - 999, "away")):
                server.COPY_STATUS.write_text(json.dumps({"error": error, "since": since}))
                self.assertEqual(server.copy_problem(), shown)
        self.assertIn("away", fleet.problem({"role": "git", "down": [], "git_copy": "away"}))
        self.assertIsNone(fleet.problem({"role": "git", "down": [], "git_copy": None}))

    def test_backup(self):
        server.ensure(self.fleet)
        with tempfile.TemporaryDirectory() as d:
            d = Path(d)
            (d / "data").mkdir()
            (d / "data/forgejo.db").touch()
            good = subprocess.run(["tar", "-C", str(d / "data"), "-c", "."], capture_output=True).stdout
            answer = [good]
            with mock.patch.multiple(fleet, BACKUPS=d / "b", STATE=d / "fleet.json", status=lambda vm: {"role": "git"},
                                     remote=lambda address, command, out: out.write(answer[0])):  # fmt: skip
                fleet.save(self.fleet)
                for i in range(server.KEEP + 2):
                    (d / "b/git").mkdir(parents=True, exist_ok=True)
                    (d / f"b/git/2020-01-0{i + 1}_000000.tar").touch()
                with contextlib.redirect_stdout(io.StringIO()):
                    fleet.cmd_git(Namespace(action="backup", file=None))
                kept = sorted(p.name for p in (d / "b/git").iterdir())
                self.assertEqual((len(kept), kept[0]), (server.KEEP, "2020-01-04_000000.tar"))
                answer[0] = good[:100]
                with self.assertRaises(fleet.Failed):
                    fleet.cmd_git(Namespace(action="backup", file=None))
                self.assertEqual(sorted(p.name for p in (d / "b/git").iterdir()), kept)


class Copy(unittest.TestCase):
    def setUp(self):
        d = tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)
        self.dir = Path(d.name)
        subprocess.run(["git", "init", "-q", "--bare", "-b", "main", str(self.dir / "server.git")], check=True)
        self.repo = copy.Repository(self.dir / "work", str(self.dir / "server.git"))
        self.deploys, self.objects, self.released, self.docs = [], {}, [], {}
        p = mock.patch.multiple(
            copy, TOKEN=self.dir / "none", deployments=self.pending, versions_of=lambda i: {k: dict(v) for k, v in self.objects[i][0].items()},
            definitions=lambda kind, wanted: {n: self.objects[self.now][1][kind, n] for n in wanted}, releases=lambda: self.released,
            document=lambda r: self.docs[r["kind"], r["name"]],
        )  # fmt: skip
        p.start()
        self.addCleanup(p.stop)
        self.again = False

    def pending(self, done):
        todo = [d for d in self.deploys if not done or d["id"] > done["id"]]
        return (self.deploys[-1:], True) if self.again else (todo, False)

    def deploy(self, number, comment=None, by="jansen", **objects):
        """objects: name=(version, definition), all of them instances."""
        self.now = number
        self.objects[number] = ({"template": {}, "device": {}, "instance": {n: v for n, (v, _) in objects.items()}}, {("instance", n): d for n, (_, d) in objects.items()})
        self.deploys.append({"id": number, "nodes": ["plc-1", "plc-2"], "at": f"2026-01-01T00:00:0{number}+00:00", "by": by, "comment": comment})
        copy.copy(self.repo)

    def server(self, *args):
        return subprocess.run(["git", "-C", str(self.dir / "server.git"), *args], check=True, text=True, capture_output=True).stdout

    def test_one_commit_for_every_deploy(self):
        self.deploy(1, "Start", TA100100=("1.0.0", {"a": 1}), TA100200=("1.0.0", {}))
        self.deploy(2, by="eva <x>", TA100100=("1.1.0", {"a": 2}))
        self.assertEqual(self.server("log", "--format=%s|%an|%aI").splitlines(), ["Deploy 2|eva x|2026-01-01T00:00:02+00:00", "Start|jansen|2026-01-01T00:00:01+00:00"])
        self.assertIn("- instance TA100100 1.0.0 -> 1.1.0\n- instance TA100200 removed", self.server("log", "-1", "--format=%b"))
        self.assertEqual(self.server("ls-tree", "-r", "--name-only", "main").split(), ["README.md", "objects/TA100100.json", "versions.json"])
        copy.copy(self.repo)
        self.assertEqual(len(self.server("log", "--format=%h").split()), 2, "nothing new, no commit")

    def test_somebody_else_pushed_or_the_server_was_away(self):
        self.deploy(1, A=("1.0.0", {}))
        with mock.patch.object(copy.Repository, "push", side_effect=copy.Failed("away")), self.assertRaises(copy.Failed):
            self.deploy(2, A=("1.0.1", {"x": 1}))
        copy.copy(self.repo)
        self.assertEqual(self.server("log", "--format=%s").split("\n")[0], "Deploy 2")
        other = self.dir / "other"
        subprocess.run(["git", "clone", "-q", str(self.dir / "server.git"), str(other)], check=True)
        (other / "own.txt").write_text("mine")
        for a in (["add", "."], ["-c", "user.name=a", "-c", "user.email=a@b", "commit", "-qm", "own"], ["push", "-q"]):
            subprocess.run(["git", "-C", str(other), *a], check=True)
        self.deploy(3, A=("1.0.2", {"x": 2}))
        self.assertEqual(self.server("log", "--format=%s").split("\n")[:3], ["Deploy 3", "own", "Deploy 2"])
        self.assertIn("own.txt", self.server("ls-tree", "--name-only", "main"))

    def test_an_older_configuration_was_put_back(self):
        self.deploy(1, A=("1.0.0", {"x": 1}), B=("1.0.0", {}))
        self.again = True
        self.deploys.clear()
        self.deploy(1, A=("1.0.0", {"x": 9}))
        self.assertIn('"x": 9', self.server("show", "main:objects/A.json"))
        self.assertNotIn("objects/B.json", self.server("ls-tree", "-r", "--name-only", "main"))

    def test_displays(self):
        self.docs = {("display", "Tank 1"): {"v": 1}, ("symbol", "Pump"): {}}
        r = lambda kind, name, version, at: {"kind": kind, "name": name, "version": version, "by": "piet", "at": f"2026-01-02T00:00:0{at}+00:00"}  # noqa: E731
        self.released = [r("display", "Tank 1", "1.0.0", 1), r("symbol", "Pump", "1.0.0", 1)]
        copy.copy(self.repo)
        self.released, self.docs["display", "Tank 1"] = [r("display", "Tank 1", "1.1.0", 2)], {"v": 2}
        copy.copy(self.repo)
        self.assertEqual(self.server("log", "--format=%s").splitlines(), ["Removed: 1 displays and symbols", "Released: display Tank 1 1.1.0", "Released: 2 displays and symbols"])
        self.assertEqual(self.server("ls-tree", "-r", "--name-only", "main").splitlines(), ["README.md", "displays/Tank 1.json", "versions.json"])

    def test_scripts_are_files_and_passwords_stay_out(self):
        d = {"scripts": [{"name": "check", "code": "a = 1\nb = 2"}], "options": {"password": "geheim", "Community": "geheim", "x": ["enc1:geheim"]}, "text": "one\ntwo"}
        copy.put(self.dir, "Pump", d)
        self.assertEqual((self.dir / "Pump/check.py").read_text(), "a = 1\nb = 2\n")
        text = (self.dir / "Pump.json").read_text()
        self.assertNotIn("geheim", text)
        self.assertEqual((json.loads(text)["text"], json.loads(text)["scripts"][0]["code"]), (["one", "two"], "see Pump/check.py"))
        copy.put(self.dir, "Pump", {})
        self.assertFalse((self.dir / "Pump").exists())
        self.assertEqual(d["scripts"][0]["code"], "a = 1\nb = 2")

    def test_file_names(self):
        self.assertEqual(copy.safe("TA100100"), "TA100100")
        names = ["../../etc/passwd", "..", ".git", "a/b", "a\\b", "a:b", "x" * 500, "x" * 501, " a", "a ", "a."]
        files = [copy.safe(n) for n in names]
        self.assertEqual(len(set(files)), len(names))
        for f in files:
            self.assertFalse(re.search(r'[/\\:*?"<>|]', f) or f.startswith(".") or f.endswith((" ", ".")) or len(f) > 200, f)


if __name__ == "__main__":
    unittest.main()

"""Keeps a copy of the configuration in the git server, with one commit for every deploy. Runs on
the git server as `skipper-git-copy.service`. See docs/git-server.md.

It looks in the configuration database by itself, so nothing on the other servers waits for git:
when this VM is off, a deploy works as always and gets its commit later. The database stays the
truth; nothing is ever read back from git.

What was copied is in `versions.json` in the repository itself, so there is no other state.
"""

import hashlib
import json
import os
import re
import shutil
import ssl
import subprocess
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path

HOME = Path("/var/lib/skipper/git-copy")
TOKEN = Path("/etc/skipper/git-token")
CA = Path("/etc/skipper-tls/ca.crt")
SERVER = "https://127.0.0.1"
OWNER, REPOSITORY = "skipper", "configuration"
EVERY = 30  # seconds

FOLDERS = {"template": "templates", "instance": "objects", "device": "plcs"}
HIDDEN = re.compile(r"password|passwd|secret|community|token", re.I)
README = """# Configuration of Skipper

Made by Skipper after every deploy: do not change anything here. Skipper never reads it back, and
the next deploy overwrites it. Passwords are left out.

| Folder | What |
|---|---|
| `templates` | Templates; the scripts of a template are in a folder with its name |
| `objects` | Objects |
| `plcs` | PLCs and other devices |
| `displays`, `symbols`, ... | What operators see: the released version |

`versions.json` has the version of everything.

De configuratie van Skipper, na elke deploy vanzelf bijgewerkt. Verander hier niets: Skipper leest
het niet terug.
"""


class Failed(Exception):
    pass


# --- the database --------------------------------------------------------------------


def query(sql):
    """Rows, one JSON value each."""
    r = subprocess.run(["psql", os.environ["SKIPPER_CONFIG_DB"], "-XqAt", "-v", "ON_ERROR_STOP=1"], input=sql, text=True,
                       capture_output=True, env={**os.environ, "PGCONNECT_TIMEOUT": "5"})  # fmt: skip
    if r.returncode:
        lines = r.stderr.strip().splitlines() or ["no answer"]
        raise Failed(f"configuration database: {lines[0]}")
    return [json.loads(x) for x in r.stdout.splitlines() if x]


def literal(value):
    """JSON as a constant in SQL."""
    return "'" + json.dumps(value).replace("'", "''") + "'"


def has(table):
    return query(f"SELECT to_json(to_regclass('{table}') IS NOT NULL)") == [True]


def sign():
    """Changes when there is something new."""
    parts = []
    if has("deployment"):
        parts.append(query("SELECT json_build_array(max(id), max(deployed_at)) FROM deployment"))
    if has("hmi_release"):
        parts.append(query("SELECT to_json(md5(string_agg(format('%s/%s/%s', kind, name, version), ',' ORDER BY kind, name))) FROM hmi_release"))
    return parts


def deployments(done):
    """(those that git does not have yet, whether to write everything again). Servers that share
    the PLCs get the same deployment in one transaction, so at the same moment: one commit."""
    if not has("deployment"):
        return [], False
    known = done and query(f"SELECT to_json(id) FROM deployment WHERE id = {int(done['id'])} AND to_json(deployed_at) #>> '{{}}' = {quoted(done['at'])}")
    after = int(done["id"]) if known else 0
    rows = query(f"""SELECT json_build_object('id', max(id), 'nodes', json_agg(node ORDER BY node), 'at', deployed_at,
        'by', deployed_by, 'comment', max(comment)) FROM deployment WHERE id > {after} GROUP BY deployed_at, deployed_by ORDER BY max(id)""")
    # An older configuration was put back: what git has does not lead to it, so only the state now.
    return (rows[-1:], True) if done and not known else (rows, False)


def quoted(text):
    return "'" + str(text).replace("'", "''") + "'"


def versions_of(deployment):
    out = {kind: {} for kind in FOLDERS}
    for kind, name, version in query(f"SELECT json_build_array(kind, name, version) FROM deployment_object WHERE deployment_id = {int(deployment)}"):
        out.setdefault(kind, {})[name] = version
    return out


def definitions(kind, wanted):
    """name -> definition, of {name: version}"""
    items = [{"name": n, "version": v} for n, v in wanted.items()]
    out = {}
    for i in range(0, len(items), 1000):
        out.update(query(f"""SELECT json_build_array(v.name, v.definition) FROM json_to_recordset({literal(items[i:i + 1000])}) AS w(name text, version text)
            JOIN object_version v ON v.kind = {quoted(kind)} AND v.name = w.name AND v.version = w.version"""))
    return out


def releases():
    if not has("hmi_release"):
        return []
    return query("""SELECT json_build_object('kind', kind, 'name', name, 'version', version, 'by', released_by, 'at', released_at)
        FROM hmi_release ORDER BY released_at, kind, name""")


def document(r):
    rows = query(f"""SELECT json_build_array(doc) FROM hmi_doc WHERE kind = {quoted(r['kind'])} AND name = {quoted(r['name'])}
        AND format('%s.%s.%s', major, minor, patch) = {quoted(r['version'])}""")
    return rows[0][0] if rows else None


# --- files -----------------------------------------------------------------------------


def safe(name):
    """A file name for every name, that also works on Windows. Never another folder."""
    text = "".join(c if c.isalnum() or c in " _-$+=,()." else f"%{ord(c):02X}" for c in name)
    if text != text.strip(" ") or text.startswith(".") or text.endswith("."):
        text = "%" + text.strip(" .")
    if len(text.encode()) > 180 or text.startswith("%"):
        text = text.encode()[:150].decode(errors="ignore") + "-" + hashlib.sha256(name.encode()).hexdigest()[:8]
    return text


def readable(value, key=""):
    """Without passwords, and a text of more lines as a list, so that git shows which line changed."""
    if isinstance(value, dict):
        return {k: readable(v, k) for k, v in value.items()}
    if isinstance(value, list):
        return [readable(v, key) for v in value]
    if isinstance(value, str):
        if value and (HIDDEN.search(key) or value.startswith("enc1:")):
            return "(left out)"
        if "\n" in value:
            return value.split("\n")
    return value


def write(path, text):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text)


def dump(value):
    return json.dumps(value, indent=2, ensure_ascii=False, sort_keys=True) + "\n"


def remove(folder, name):
    (folder / f"{safe(name)}.json").unlink(missing_ok=True)
    shutil.rmtree(folder / safe(name), ignore_errors=True)


def put(folder, name, definition):
    remove(folder, name)
    scripts = definition.get("scripts") if isinstance(definition, dict) else None
    if isinstance(scripts, list) and scripts:
        definition = {**definition, "scripts": [dict(s) for s in scripts]}
        for s in definition["scripts"]:
            if isinstance(s.get("code"), str):
                file = f"{safe(name)}/{safe(s.get('name', 'script'))}.py"
                write(folder / file, s["code"].rstrip("\n") + "\n")
                s["code"] = f"see {file}"
    write(folder / f"{safe(name)}.json", dump(readable(definition)))


# --- git ---------------------------------------------------------------------------------


class Repository:
    def __init__(self, folder=None, url=None):
        self.dir = folder or HOME / "work"
        self.url = url or f"{SERVER}/{OWNER}/{REPOSITORY}.git"

    def git(self, *args, check=True, **env):
        # The token in the environment: the arguments of a program are visible to everybody.
        header = f"Authorization: token {TOKEN.read_text().strip()}" if TOKEN.exists() else "X-Skipper: 1"
        settings = {"http.extraHeader": header, "http.sslCAInfo": str(CA), "http.proxy": "", "core.quotePath": "false", "gc.autoDetach": "false"}
        for i, (k, v) in enumerate(settings.items()):
            env |= {f"GIT_CONFIG_KEY_{i}": k, f"GIT_CONFIG_VALUE_{i}": v}
        env |= {"GIT_CONFIG_COUNT": str(len(settings)), "GIT_TERMINAL_PROMPT": "0", "GIT_COMMITTER_NAME": "Skipper", "GIT_COMMITTER_EMAIL": "skipper@git.invalid"}
        r = subprocess.run(["git", "-C", str(self.dir), *args], text=True, capture_output=True, env={**os.environ, **env}, timeout=1800)
        if check and r.returncode:
            lines = r.stderr.strip().splitlines() or [str(r.returncode)]
            raise Failed(f"git {args[0]}: {lines[-1]}")
        return r

    def there(self, name):
        return self.git("rev-parse", "-q", "--verify", name, check=False).returncode == 0

    def refresh(self):
        """What the server has, with the commits that could not be pushed yet."""
        if not (self.dir / ".git").is_dir():
            shutil.rmtree(self.dir, ignore_errors=True)
            self.dir.mkdir(parents=True)
            self.git("init", "-q", "-b", "main")
            self.git("remote", "add", "origin", self.url)
        self.git("fetch", "-q", "--prune", "origin")
        server = self.there("refs/remotes/origin/main")
        if server and not (self.there("HEAD") and self.git("merge-base", "--is-ancestor", "origin/main", "HEAD", check=False).returncode == 0):
            self.git("checkout", "-q", "-f", "-B", "main", "origin/main")
        if self.there("HEAD"):
            self.git("reset", "-q", "--hard")
        self.git("clean", "-q", "-ffdx")

    def commit(self, message, by, at):
        self.git("add", "-A")
        if self.git("diff", "--cached", "--quiet", check=False).returncode == 0:
            return
        name = re.sub(r"[<>\x00-\x1f]", "", by or "").strip() or "unknown"
        mail = re.sub(r"[^A-Za-z0-9._-]", "-", name) + "@skipper.invalid"
        self.git("commit", "-q", "--no-verify", "-m", message, GIT_AUTHOR_NAME=name, GIT_AUTHOR_EMAIL=mail, GIT_AUTHOR_DATE=at, GIT_COMMITTER_DATE=at)

    def push(self):
        if self.there("HEAD") and not (self.there("refs/remotes/origin/main") and self.git("rev-list", "-n1", "origin/main..HEAD").stdout == ""):
            self.git("push", "-q", "origin", "main")

    @property
    def versions(self):
        try:
            return json.loads((self.dir / "versions.json").read_text())
        except (OSError, ValueError):
            return {}

    @versions.setter
    def versions(self, value):
        write(self.dir / "versions.json", dump(value))


def ensure_repository():
    """Made on the server when it is not there."""
    def ask(path, body=None):
        context = ssl.create_default_context(cafile=str(CA))
        opener = urllib.request.build_opener(urllib.request.ProxyHandler({}), urllib.request.HTTPSHandler(context=context))
        request = urllib.request.Request(f"{SERVER}/api/v1/{path}", data=json.dumps(body).encode() if body else None,
                                         headers={"Authorization": f"token {TOKEN.read_text().strip()}", "Content-Type": "application/json"})  # fmt: skip
        try:
            with opener.open(request, timeout=20) as r:
                return r.status
        except urllib.error.HTTPError as e:
            return e.code
        except OSError as e:
            raise Failed(f"git server: {getattr(e, 'reason', e)}") from None

    status = ask(f"repos/{OWNER}/{REPOSITORY}")
    if status == 404:
        status = ask("user/repos", {"name": REPOSITORY, "private": True, "default_branch": "main", "description": "Configuration of Skipper, after every deploy"})
    if status not in (200, 201):
        raise Failed(f"git server: status {status} for the repository {OWNER}/{REPOSITORY}")


# --- the copy ------------------------------------------------------------------------------


def lines_of(changes, most=100):
    out = [f"- {x}" for x in changes[:most]]
    return "\n".join(out + ([f"- ... and {len(changes) - most} more"] if len(changes) > most else []))


def difference(was, now):
    """(new or changed, gone, as text) of {name: version}"""
    changed = {n: v for n, v in now.items() if was.get(n) != v}
    gone = [n for n in was if n not in now]
    text = [f"{n} {was[n] + ' -> ' if n in was else 'new, '}{v}" for n, v in sorted(changed.items())]
    return changed, gone, text + [f"{n} removed" for n in sorted(gone)]


def copy_deployment(repo, d, again):
    state, now, changes = repo.versions, versions_of(d["id"]), []
    was = state.get("objects", {})
    for kind, folder in FOLDERS.items():
        folder = repo.dir / folder
        if again:
            shutil.rmtree(folder, ignore_errors=True)
        changed, gone, text = difference(was.get(kind, {}), now[kind])
        for name in gone:
            remove(folder, name)
        # The same version can hold something else then, so everything is written again.
        for name, definition in definitions(kind, now[kind] if again else changed).items():
            put(folder, name, definition)
        changes += [f"{kind} {x}" for x in text]
    write(repo.dir / "README.md", README)
    repo.versions = {**state, "deployment": {"id": d["id"], "at": d["at"]}, "objects": now}
    title = (d["comment"] or "").strip() or f"Deploy {d['id']}"
    how = "\nAn older configuration was put back; this is everything as it is now.\n" if again else ""
    repo.commit(f"{title}\n\nDeploy {d['id']} to {', '.join(d['nodes'])} by {d['by']}\n{how}\n{lines_of(changes)}", d["by"], d["at"])


def copy_displays(repo):
    """The database only knows what is released now, so a display that was released twice in
    between gets one commit."""
    state, rows = repo.versions, releases()
    was = state.get("displays", {})
    groups = {}
    for r in rows:
        if was.get(r["kind"], {}).get(r["name"]) != r["version"]:
            groups.setdefault((r["at"], r["by"]), []).append(r)
    write(repo.dir / "README.md", README)
    for (at, by), group in groups.items():
        for r in group:
            if (doc := document(r)) is None:
                continue
            put(repo.dir / f"{safe(r['kind'])}s", r["name"], doc)
            was.setdefault(r["kind"], {})[r["name"]] = r["version"]
        repo.versions = {**state, "displays": was}
        what = [f"{r['kind']} {r['name']} {r['version']}" for r in group]
        repo.commit(f"Released: {what[0] if len(what) == 1 else f'{len(what)} displays and symbols'}\n\n{lines_of(what)}", by, at)
    there = {(r["kind"], r["name"]) for r in rows}
    if gone := [(k, n) for k, names in was.items() for n in names if (k, n) not in there]:
        for kind, name in gone:
            remove(repo.dir / f"{safe(kind)}s", name)
            del was[kind][name]
        repo.versions = {**state, "displays": was}
        repo.commit(f"Removed: {len(gone)} displays and symbols\n\n{lines_of([' '.join(x) for x in gone])}", "Skipper", time.strftime("%Y-%m-%dT%H:%M:%S%z"))


def copy(repo):
    repo.refresh()
    todo, again = deployments(repo.versions.get("deployment"))
    for d in todo:
        copy_deployment(repo, d, again)
    copy_displays(repo)
    repo.push()
    return len(todo)


def tell(error):
    """For `skipper-node status`."""
    path = HOME / "status.json"
    try:
        was = json.loads(path.read_text())
    except (OSError, ValueError):
        was = {}
    if was.get("error") == error and was:
        return
    # Another error is still the same trouble.
    since = was["since"] if was.get("error") and error else time.time()
    tmp = path.with_suffix(".new")
    tmp.write_text(json.dumps({"error": error, "since": since}))
    tmp.replace(path)
    if error:
        print(f"no copy of the configuration: {error}", flush=True)
    elif was.get("error"):
        print("the copy of the configuration works again", flush=True)


def main():
    HOME.mkdir(parents=True, exist_ok=True)
    repo, done = Repository(), None
    while True:
        try:
            now = sign()
            if now != done:
                ensure_repository()
                if n := copy(repo):
                    print(f"{n} deploy(s) copied", flush=True)
                done = now
            tell(None)
        except (Failed, OSError, subprocess.TimeoutExpired) as e:
            tell(str(e))
        time.sleep(EVERY)


if __name__ == "__main__":
    sys.exit(main())

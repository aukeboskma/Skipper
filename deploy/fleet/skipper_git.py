"""A git server (Forgejo) on a VM of its own. Part of `skipper-fleet`, which keeps the password
of the first user and the backups, and of `skipper-node`, which sets up the server. The copy of
the configuration that Skipper puts there is made by skipper_git_copy.py. See docs/git-server.md.

Unlike the broker this VM holds work that is nowhere else, so it is in the nightly backup.
"""

import contextlib
import datetime
import json
import os
import pwd
import re
import secrets
import shutil
import ssl
import subprocess
import tempfile
import time
import urllib.error
import urllib.request
from pathlib import Path

# The release with long support: until July 2027. Raise it here for a newer one, and in
# skipper_mirror.py. https://forgejo.org/docs/latest/admin/release-schedule/
VERSION = "15.0.15"
SOURCE = "https://code.forgejo.org/forgejo/forgejo/releases/download"
# Every download is signed with this key; see https://forgejo.org/download/
KEY = "EB114F5E6C0DC2BCDD183550A4B61A2DC5923710"
KEYS = f"https://keys.openpgp.org/vks/v1/by-fingerprint/{KEY}"

PROGRAM = Path("/usr/local/bin/forgejo")
CONF = Path("/etc/forgejo/app.ini")
UNIT = Path("/etc/systemd/system/forgejo.service")
# Everything that has to be in a backup, also the keys of Forgejo itself.
DATA = Path("/var/lib/forgejo")
KEYS_DIR = DATA / "keys"
USER = "git"
# What the copy of the configuration logs in with; the user `skipper` may read it.
TOKEN = Path("/etc/skipper/git-token")
COPY_STATUS = Path("/var/lib/skipper/git-copy/status.json")

# The first user is a person, the second one makes the copy of the configuration.
FIRST, COPY = "beheerder", "skipper"
# A fault of the copy that lasts shorter may be a restart of something.
PATIENCE = 120
KEEP = 7


# --- on the git server --------------------------------------------------------------


def app_ini(node, s, keys):
    tls, address = node.tls(), s["address"]
    return f"""; {node.MARK}: change it on the management VM.
APP_NAME = Skipper git
RUN_USER = {USER}
RUN_MODE = prod
WORK_PATH = {DATA}

[server]
PROTOCOL = https
HTTP_ADDR = 0.0.0.0
HTTP_PORT = 443
DOMAIN = {address}
ROOT_URL = https://{address}/
CERT_FILE = {tls.CERT}
KEY_FILE = {tls.key_of(USER)}
SSL_MIN_VERSION = TLSv1.2
; One way in is enough: git goes over https as well.
DISABLE_SSH = true
; Nothing on a page comes from the internet.
OFFLINE_MODE = true
LFS_START_SERVER = true
LFS_JWT_SECRET = {keys["lfs"]}

[database]
DB_TYPE = sqlite3
PATH = {DATA}/forgejo.db
SQLITE_JOURNAL_MODE = WAL

[repository]
ROOT = {DATA}/repositories
DEFAULT_BRANCH = main
DEFAULT_PRIVATE = private

[security]
INSTALL_LOCK = true
SECRET_KEY = {keys["secret"]}
INTERNAL_TOKEN = {keys["internal"]}

[oauth2]
ENABLED = false
JWT_SECRET = {keys["oauth"]}

[service]
DISABLE_REGISTRATION = true
REQUIRE_SIGNIN_VIEW = true

[openid]
ENABLE_OPENID_SIGNIN = false
ENABLE_OPENID_SIGNUP = false

[mailer]
ENABLED = false

[actions]
ENABLED = false

[packages]
ENABLED = false

[cron.update_checker]
ENABLED = false

; For the page Logs of Skipper.
[log]
MODE = console
LEVEL = Warn
"""


def unit(node):
    return f"""# {node.MARK}
[Unit]
Description=Forgejo, the git server of Skipper
After=network-online.target
Wants=network-online.target

[Service]
User={USER}
Group={USER}
WorkingDirectory={DATA}
Environment=USER={USER} HOME={DATA} FORGEJO_WORK_DIR={DATA}
ExecStart={PROGRAM} web --config {CONF}
Restart=always
RestartSec=2
# Port 443 without being root.
AmbientCapabilities=CAP_NET_BIND_SERVICE
CapabilityBoundingSet=CAP_NET_BIND_SERVICE
NoNewPrivileges=true
ProtectSystem=full
ProtectHome=true
PrivateTmp=true

[Install]
WantedBy=multi-user.target
"""


def own_keys(node):
    """Made once, by Forgejo itself. They are in the backup: without them it cannot read what
    it stored encrypted."""
    if not KEYS_DIR.exists():
        user = pwd.getpwnam(USER)
        new = KEYS_DIR.with_name("keys.new")
        shutil.rmtree(new, ignore_errors=True)
        new.mkdir(mode=0o700)
        for name, kind in (("secret", "SECRET_KEY"), ("internal", "INTERNAL_TOKEN"), ("lfs", "JWT_SECRET"), ("oauth", "JWT_SECRET")):
            text = node.output(str(PROGRAM), "generate", "secret", kind)
            if not text:
                raise node.Failed("Forgejo does not start on this VM")
            node.tls().put(new / name, text, 0o600, user.pw_uid, user.pw_gid)
        os.chown(new, user.pw_uid, user.pw_gid)
        new.rename(KEYS_DIR)
    return {p.name: p.read_text().strip() for p in KEYS_DIR.iterdir()}


def installed(node):
    m = re.search(r"version (\d+\.\d+\.\d+)", node.output(str(PROGRAM), "--version")) if PROGRAM.exists() else None
    return m and m[1]


def verify(node, file, signature, key, fingerprint=KEY):
    """Whether Forgejo's own key signed this file. Only the fingerprint counts, so the key may
    come from anywhere."""
    ring = key.with_suffix(".gpg")
    r = subprocess.run(["gpg", "--batch", "--yes", "--dearmor", "-o", str(ring), str(key)], capture_output=True)
    if r.returncode == 0:
        r = subprocess.run(["gpgv", "--status-fd", "1", "--keyring", str(ring), str(signature), str(file)], text=True, capture_output=True)
        good = [x.split()[-1] for x in r.stdout.splitlines() if x.startswith("[GNUPG:] VALIDSIG ")]
        if r.returncode == 0 and good == [fingerprint]:
            return
    raise node.Failed("the signature of the download of Forgejo is not right; nothing installed")


def download(node):
    """The program, from the internet or from the update server."""
    server = node.part("skipper_updates").current()
    source, keys = (f"https://{server['address']}/forgejo", f"https://{server['address']}/keys/forgejo.asc") if server else (SOURCE, KEYS)
    name = f"forgejo-{VERSION}-linux-{node.output('dpkg', '--print-architecture')}"
    with tempfile.TemporaryDirectory(dir="/var/tmp") as d:
        d = Path(d)
        try:
            for url, to in ((keys, "key.asc"), (f"{source}/v{VERSION}/{name}.asc", "signature.asc"), (f"{source}/v{VERSION}/{name}", "forgejo")):
                node.run("curl", "-fsSL", "--retry", "2", "--connect-timeout", "20", "-m", "900", "-o", str(d / to), url)
        except node.Failed:
            raise node.Failed(f"cannot download Forgejo from {source}" + (
                "; is the update server up to date? (Updateserver > Bijwerken on the management page)" if server else "")) from None  # fmt: skip
        verify(node, d / "forgejo", d / "signature.asc", d / "key.asc")
        new = PROGRAM.with_name("forgejo.new")
        shutil.copyfile(d / "forgejo", new)
        new.chmod(0o755)
    return new


def needs_apply(node, s):
    if installed(node) != VERSION or not CONF.exists() or not KEYS_DIR.exists() or not TOKEN.exists():
        return True
    texts = {CONF: app_ini(node, s, own_keys(node)), UNIT: unit(node), node.ENV: node.env_text(s, ["config"])}
    return any(not p.exists() or p.read_text() != text for p, text in texts.items())


def apply(node, s):
    if not node.tls().offers(s):
        raise node.Failed("the git server needs a certificate; first run: sudo skipper-fleet update")
    node.apt("install", "git", "git-lfs", "curl", "gnupg", "gpgv", "postgresql-client")
    if subprocess.run(["getent", "passwd", USER], capture_output=True).returncode:
        node.run("adduser", "--quiet", "--system", "--group", "--home", str(DATA), "--shell", "/usr/sbin/nologin", USER, stdout=subprocess.DEVNULL)
    user = pwd.getpwnam(USER)
    DATA.mkdir(mode=0o750, exist_ok=True)
    os.chown(DATA, user.pw_uid, user.pw_gid)
    restart = False
    if (was := installed(node)) != VERSION:
        new = download(node)
        node.run("systemctl", "stop", "forgejo") if was else None
        if was and (DATA / "forgejo.db").exists():
            # A new version changes the database at its first start.
            shutil.copy2(DATA / "forgejo.db", DATA / f"forgejo.db.before-{VERSION}")
        new.replace(PROGRAM)
        restart = True
    keys = own_keys(node)
    restart |= node.tls().install(s, USER)
    CONF.parent.mkdir(mode=0o755, exist_ok=True)
    restart |= node.tls().put(CONF, app_ini(node, s, keys), 0o640, 0, user.pw_gid)
    if node.write(UNIT, unit(node), 0o644):
        node.run("systemctl", "daemon-reload")
        restart = True
    node.run("systemctl", "enable", "-q", "forgejo", "skipper-git-copy")
    if restart or node.output("systemctl", "is-active", "forgejo") != "active":
        node.run("systemctl", "restart", "forgejo")
    answers(node)
    accounts(node, s)
    node.write(node.ENV, node.env_text(s, ["config"]))
    node.run("systemctl", "restart", "skipper-git-copy")
    node.check(s)


def ask(path, token=None):
    """The answer of Forgejo on this VM: (status, text)."""
    context = ssl.create_default_context(cafile="/etc/skipper-tls/ca.crt")
    opener = urllib.request.build_opener(urllib.request.ProxyHandler({}), urllib.request.HTTPSHandler(context=context))
    request = urllib.request.Request(f"https://127.0.0.1/{path}", headers={"Authorization": f"token {token}"} if token else {})
    try:
        with opener.open(request, timeout=10) as r:
            return r.status, r.read().decode()
    except urllib.error.HTTPError as e:
        return e.code, ""


def answers(node, wait=120):
    """The first start, and that of a new version, takes a while."""
    end = time.monotonic() + wait
    while True:
        try:
            status, _ = ask("api/healthz")
            if status == 200:
                return
            why = f"status {status}"
        except OSError as e:
            why = str(getattr(e, "reason", e))
        if time.monotonic() > end:
            raise node.Failed(f"the git server does not answer ({why}); see: journalctl -u forgejo -n 50")
        time.sleep(1)


def forgejo(node, *args):
    r = subprocess.run(["sudo", "-u", USER, "env", f"HOME={DATA}", f"FORGEJO_WORK_DIR={DATA}", str(PROGRAM), "--config", str(CONF), *args],
                       text=True, capture_output=True, cwd="/")  # fmt: skip
    if r.returncode:
        # Not the command itself: a password can be in it.
        lines = (r.stderr.strip() or r.stdout.strip()).splitlines()
        raise node.Failed(f"forgejo {' '.join(args[:3])}: {lines[-1] if lines else 'failed'}")
    return r.stdout


def users(node):
    rows = [x.split() for x in forgejo(node, "admin", "user", "list").splitlines()[1:]]
    return {r[1] for r in rows if len(r) > 1}


def accounts(node, s):
    there = users(node)
    if FIRST not in there:
        forgejo(node, "admin", "user", "create", "--admin", "--username", FIRST, "--email", f"{FIRST}@git.invalid",
                "--password", s["git"]["password"], "--must-change-password=true")  # fmt: skip
    if COPY not in there:
        # Nobody knows this password: it only works with its token.
        forgejo(node, "admin", "user", "create", "--username", COPY, "--email", f"{COPY}@git.invalid",
                "--password", secrets.token_hex(24), "--must-change-password=false")  # fmt: skip
    if not TOKEN.exists() or ask("api/v1/user", TOKEN.read_text().strip())[0] != 200:
        token = forgejo(node, "admin", "user", "generate-access-token", "--username", COPY, "--raw",
                        "--token-name", f"copy-{time.strftime('%Y%m%d-%H%M%S')}", "--scopes", "write:repository,write:user").strip()  # fmt: skip
        node.write(TOKEN, token + "\n")


def copy_problem():
    """Why the copy of the configuration does not work, when that lasts."""
    with contextlib.suppress(OSError, ValueError, KeyError):
        st = json.loads(COPY_STATUS.read_text())
        if st["error"] and time.time() - st["since"] > PATIENCE:
            return st["error"]
    return None


@contextlib.contextmanager
def stopped(node):
    node.run("systemctl", "stop", "skipper-git-copy", "forgejo")
    try:
        yield
    finally:
        node.run("systemctl", "start", "forgejo", "skipper-git-copy")


def backup(node):
    """Everything as a tar. Forgejo stops for it, so that repositories and database fit."""
    if node.settings()["role"] != "git":
        raise node.Failed("this VM is not the git server")
    with stopped(node):
        node.run("tar", "-C", str(DATA), "--exclude=./tmp", "--exclude=./forgejo.db.before-*", "-c", ".")


def restore(node, stream):
    """What was there stays next to it, until the next time."""
    s = node.settings()
    if s["role"] != "git":
        raise node.Failed("this VM is not the git server")
    new, old = DATA.with_name("forgejo.new"), DATA.with_name("forgejo.old")
    shutil.rmtree(new, ignore_errors=True)
    new.mkdir(mode=0o750)
    try:
        node.run("tar", "-C", str(new), "-x", "--no-same-owner", stdin=stream)
        if not (new / "forgejo.db").exists() or not (new / "keys").is_dir():
            raise node.Failed("this is not a backup of the git server")
        node.run("chown", "-R", f"{USER}:{USER}", str(new))
        with stopped(node):
            shutil.rmtree(old, ignore_errors=True)
            DATA.rename(old)
            new.rename(DATA)
            # It is with other keys.
            node.tls().put(CONF, app_ini(node, s, own_keys(node)), 0o640, 0, pwd.getpwnam(USER).pw_gid)
    finally:
        shutil.rmtree(new, ignore_errors=True)
    apply(node, s)


def new_password(node, password):
    forgejo(node, "admin", "user", "change-password", "--username", FIRST, "--password", password, "--must-change-password=true")


# --- on the management VM ---------------------------------------------------------------


def ensure(fleet):
    """The password of the first user; whether it was added."""
    if "git" in fleet or not any(vm["role"] == "git" for vm in fleet["vms"].values()):
        return False
    fleet["git"] = {"password": secrets.token_hex(8)}
    return True


def for_node(fleet, role):
    return {"git": fleet["git"]} if role == "git" and "git" in fleet else {}


def backups(tool):
    return tool.BACKUPS / "git"


def make_backup(tool, fleet):
    """Straight to a file: this can be large."""
    (name,) = tool.by_role(fleet, "git")
    if tool.status(fleet["vms"][name]).get("role") != "git":
        raise tool.Failed(f"{name} is nog niet ingericht of niet bereikbaar; van de git-server is geen back-up gemaakt")
    folder = backups(tool)
    folder.mkdir(mode=0o700, parents=True, exist_ok=True)
    target = folder / f"{datetime.datetime.now():%Y-%m-%d_%H%M%S}.tar"
    tmp = target.with_suffix(".tmp")
    try:
        with open(os.open(tmp, os.O_CREAT | os.O_WRONLY | os.O_TRUNC, 0o600), "wb") as f:
            tool.remote(tool.address_of(fleet, name), "skipper-node git-backup", out=f)
        listing = subprocess.run(["tar", "-tf", str(tmp)], text=True, capture_output=True)
        if listing.returncode or "./forgejo.db" not in listing.stdout.splitlines():
            raise tool.Failed("de back-up van de git-server is niet compleet")
        tmp.replace(target)
    finally:
        tmp.unlink(missing_ok=True)
    for old in sorted(folder.glob("*.tar"))[:-KEEP]:
        old.unlink()
    print(f"{target} ({target.stat().st_size // 1024} kB)")


def arguments(parser):
    parser.add_argument("action", choices=["show", "password", "backup", "restore"])
    parser.add_argument("file", nargs="?")


def command(tool, args):
    fleet = tool.load()
    names = tool.by_role(fleet, "git")
    if not names or "git" not in fleet:
        raise tool.Failed("er is nog geen git-server; maak een VM met de rol git, bijvoorbeeld git-1, en geef daarna: sudo skipper-fleet apply")
    address = tool.address_of(fleet, names[0])
    if args.action == "show":
        return show(tool, fleet, address)
    if args.action == "backup":
        return make_backup(tool, fleet)
    if args.action == "password":
        password = secrets.token_hex(8)
        tool.remote(address, "skipper-node git-password", data=password.encode())
        fleet["git"]["password"] = password
        tool.save(fleet)
        return show(tool, fleet, address)
    if not args.file:
        raise tool.Failed(f"geef de naam van een back-up; ze staan in {backups(tool)}")
    path = Path(args.file) if "/" in args.file else backups(tool) / args.file
    if not path.is_file():
        raise tool.Failed(f"{path} bestaat niet; de back-ups staan in {backups(tool)}")
    print(f"Dit zet alle repositories, gebruikers en wachtwoorden van {names[0]} terug naar {path.name}.\nWat daarna is gepusht, staat er dan niet meer in.")
    if input("Typ ja om door te gaan: ").strip().lower() != "ja":
        raise tool.Failed("niets gedaan")
    with path.open("rb") as f:
        tool.remote(address, "skipper-node git-restore", data=f)
    print(f"Teruggezet. Wat er stond, is op {names[0]} bewaard in /var/lib/forgejo.old.\n"
          "De wachtwoorden zijn weer die van toen. Kwijt? Geef: sudo skipper-fleet git password")


def show(tool, fleet, address):
    print(f"Git-server:\n\n  Adres         https://{address}/\n  Gebruiker     {FIRST}\n  Wachtwoord    {fleet['git']['password']}\n\n"
          "Dit wachtwoord werkt één keer: bij het inloggen kies je zelf een ander.\n"
          "Kwijt? Een nieuw beginwachtwoord geeft: sudo skipper-fleet git password\n")  # fmt: skip
    ca = tool.TLS / "ca.crt"
    if ca.exists():
        print(f"Certificaat van de CA, voor git op je eigen pc (zie docs/git-server.md):\n\n{ca.read_text().strip()}")

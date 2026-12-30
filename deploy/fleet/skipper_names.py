"""The management VM knows the other VMs by name, and trusts the certificate of their screens.

So `https://ide-1:8443` works here, in a script as well. The names go in a block of our own in
/etc/hosts; other lines stay as they are. The certificates are the ones the VMs made themselves,
fetched over the SSH connection, which is already trusted.
"""

import json
import re
import subprocess
from pathlib import Path

HOSTS = Path("/etc/hosts")
TRUSTED = Path("/usr/local/share/ca-certificates")
CERTIFICATE = "/var/lib/skipper/tls/self-signed.crt"
BEGIN, END = "# BEGIN Skipper (written by skipper-fleet)", "# END Skipper"
BLOCK = re.compile(rf"^{re.escape(BEGIN)}\n.*?^{re.escape(END)}\n?", re.S | re.M)
PEM = re.compile(rb"\A\s*(-----BEGIN CERTIFICATE-----[A-Za-z0-9+/=\s]+-----END CERTIFICATE-----)\s*\Z")
SCREENS = ("plc", "script", "hmi", "ide")


def with_names(text, vms, own):
    """`text` of /etc/hosts with our block. On top: the first line for a name counts, and an
    older line somebody typed can have the address of a VM that is gone."""
    rest = BLOCK.sub("", text)
    lines = [f"{vm['address']} {name}" for name, vm in sorted(vms.items()) if name not in (own, "localhost")]
    return "\n".join([BEGIN, *lines, END, ""]) + rest if lines else rest


def write_hosts(vms):
    own = subprocess.run(["hostname"], capture_output=True, text=True).stdout.strip()
    text = HOSTS.read_text()
    new = with_names(text, vms, own)
    if new != text:
        # In place: /etc/hosts can be a mount.
        HOSTS.write_text(new)


def from_list(state):
    try:
        write_hosts(json.loads(state.read_text())["vms"])
    except (OSError, ValueError, KeyError) as e:
        print(f"names of the VMs: {e}")


def file_of(name):
    return TRUSTED / f"skipper-vm-{name}.crt"


def trust(tool, fleet, names):
    """Trust the certificates of `names`, and no longer those of VMs that are gone."""
    changed = False
    for name in names:
        vm = fleet["vms"].get(name)
        if not vm or vm["role"] not in SCREENS:
            continue
        r = tool.remote(vm["address"], f"cat {CERTIFICATE}", quiet=True, check=False)
        pem = PEM.match(r.stdout or b"") if r.returncode == 0 else None
        # None: a certificate of the plant itself, or not reachable now.
        if pem and not (file_of(name).exists() and file_of(name).read_bytes() == pem[1] + b"\n"):
            TRUSTED.mkdir(parents=True, exist_ok=True)
            file_of(name).write_bytes(pem[1] + b"\n")
            file_of(name).chmod(0o644)
            changed = True
    for old in TRUSTED.glob("skipper-vm-*.crt"):
        if old.stem.removeprefix("skipper-vm-") not in fleet["vms"]:
            old.unlink()
            changed = True
    if changed:
        subprocess.run(["update-ca-certificates"], capture_output=True, check=False)


def refresh(tool, fleet, names):
    """The certificates. A convenience, so a mistake here never stops the work itself."""
    try:
        trust(tool, fleet, names)
    except OSError as e:
        print(f"Let op: de certificaten van de VM's zijn hier niet bijgewerkt ({e})")

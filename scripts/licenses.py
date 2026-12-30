#!/usr/bin/env python3
"""Licenses of the Rust packages that Skipper uses.

  scripts/licenses.py check                      stops at a license that is not in ALLOWED (CI)
  scripts/licenses.py write FILE [-p PACKAGE]... [--target TRIPLE]
                                                 the texts to pass on with the programs of these
                                                 packages (all packages without -p)

ALLOWED has licenses that let Skipper keep its own. MPL-2.0 asks for the source of its own files
only: `write` says where that is. Look at the text before adding one, and never add a GPL or AGPL.
CARGO and CARGO_SOURCES work as in deploy/fleet/build-deb.sh.
"""

import argparse
import json
import os
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
ALLOWED = set(
    "MIT MIT-0 Apache-2.0 ISC BSD-2-Clause BSD-3-Clause 0BSD Zlib BSL-1.0 CC0-1.0 Unlicense "
    "Unicode-3.0 CDLA-Permissive-2.0 MPL-2.0".split()
)
FILES = re.compile(r"^(un)?licen[sc]e|^copying|^copyright|^notice", re.IGNORECASE)


def allowed(expression):
    """Whether an SPDX expression can be met with ALLOWED only. AND goes before OR."""
    # Older packages write MIT/Apache-2.0.
    tokens = re.findall(r"[()]|[^\s()]+", (expression or "").replace("/", " OR "))

    def either():
        ok = both()
        while tokens and tokens[0] == "OR":
            tokens.pop(0)
            ok = both() or ok
        return ok

    def both():
        ok = one()
        while tokens and tokens[0] == "AND":
            tokens.pop(0)
            ok = one() and ok
        return ok

    def one():
        if not tokens:
            return False
        if tokens[0] == "(":
            tokens.pop(0)
            ok = either()
            tokens[:1] = []
            return ok
        ok = tokens.pop(0) in ALLOWED
        # An exception only gives more freedom.
        if tokens[:1] == ["WITH"]:
            del tokens[:2]
        return ok

    return either() and not tokens


def packages(names=(), target=None):
    """What the programs of `names` are built with, without what only tests and builds use."""
    command = [os.environ.get("CARGO", "cargo")]
    if os.environ.get("CARGO_SOURCES"):
        command += ["--config", os.environ["CARGO_SOURCES"]]
    command += ["metadata", "--format-version", "1", "--locked"]
    if target:
        command += ["--filter-platform", target]
    m = json.loads(subprocess.run(command, cwd=ROOT, check=True, stdout=subprocess.PIPE).stdout)
    by_id = {p["id"]: p for p in m["packages"]}
    own = {by_id[i]["name"]: i for i in m["workspace_members"]}
    if unknown := set(names) - set(own):
        sys.exit(f"no such package: {', '.join(sorted(unknown))}")
    nodes = {n["id"]: n for n in m["resolve"]["nodes"]}
    todo, seen = [own[n] for n in names or own], set()
    while todo:
        i = todo.pop()
        if i not in seen:
            seen.add(i)
            todo += [d["pkg"] for d in nodes[i]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]
    return sorted((by_id[i] for i in seen if by_id[i]["source"]), key=lambda p: (p["name"], p["version"]))


def check():
    found = packages()
    wrong = [p for p in found if not allowed(p["license"])]
    for p in wrong:
        print(f"{p['name']} {p['version']}: {p['license'] or 'no license given'}")
    if wrong:
        sys.exit("Take another package, or look at the license first (see scripts/licenses.py)")
    print(f"{len(found)} packages, licenses ok")


def write(out, found):
    texts = {}
    lines = ["Rust packages in the programs of Skipper, and their licenses.", "The texts are below the list.", ""]
    for p in found:
        name = f"{p['name']} {p['version']}"
        source = f"https://crates.io/crates/{p['name']}/{p['version']}"
        lines.append(f"{name}: {p['license']}. Source: {source}")
        for f in sorted(Path(p["manifest_path"]).parent.iterdir()):
            if f.is_file() and FILES.match(f.name):
                text = "\n".join(x.rstrip() for x in f.read_text("utf-8", "replace").strip().splitlines())
                texts.setdefault(text, []).append(name)
                source = None
        if source:
            lines.append(f"    has no license file of its own; by {', '.join(p['authors']) or 'the authors at ' + source}")
    for text, names in sorted(texts.items(), key=lambda t: t[1]):
        lines += ["", "=" * 80, ", ".join(dict.fromkeys(names)), "=" * 80, "", text]
    # Named by packages without a text of their own.
    standard = Path(__file__).parent / "licenses"
    for f in sorted(standard.glob("*.txt")):
        lines += ["", "=" * 80, f"{f.stem}, for the packages without a license file", "=" * 80, "", f.read_text("utf-8").strip()]
    lines += ["", "=" * 80, "Apache-2.0, for the packages without a license file", "=" * 80, "", (ROOT / "LICENSE").read_text("utf-8").strip()]
    Path(out).write_text("\n".join(lines) + "\n", encoding="utf-8")
    print(f"{out}: {len(found)} packages")


def main():
    a = argparse.ArgumentParser(description="Licenses of the Rust packages that Skipper uses")
    sub = a.add_subparsers(dest="what", required=True)
    sub.add_parser("check")
    w = sub.add_parser("write")
    w.add_argument("file")
    w.add_argument("-p", action="append", default=[], metavar="PACKAGE")
    w.add_argument("--target")
    o = a.parse_args()
    if o.what == "check":
        check()
    else:
        write(o.file, packages(o.p, o.target))


if __name__ == "__main__":
    main()

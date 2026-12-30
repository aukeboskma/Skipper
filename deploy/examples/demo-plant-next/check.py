#!/usr/bin/env python3
"""Checks the files of this folder, without Skipper:

  python3 -B check.py                  exit code 0 = no errors
  python3 -B check.py --bundle FILE    also write one file for the import button of /ide

`cargo test -p skipper-runtime hmi_load` checks the same files with the code of Skipper itself. Both have to pass.
"""

import json
import re
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
WEB = HERE.parents[2] / "apps/skipper-runtime/web"
SIZE = {"BOOL": 0, "BYTE": 1, "CHAR": 1, "WORD": 2, "INT": 2, "D_WORD": 4, "D_INT": 4, "REAL": 4, "TIME": 4}
TEXTS = ("title", "label", "text", "description", "message")
errors = []


def err(where, what):
    errors.append(f"{where}: {what}")


def load(name):
    return json.loads((HERE / name).read_text(encoding="utf-8"))


def walk(o, path=()):
    """Every dict in a document, with where it is."""
    if isinstance(o, dict):
        yield o, path
        for k, v in o.items():
            yield from walk(v, (*path, k))
    elif isinstance(o, list):
        for v in o:
            yield from walk(v, path)


def conditions(o):
    """The attributes or tags that conditions read. Formulas are not checked."""
    for d, _ in walk(o):
        for key in ("when", "visibleWhen", "enabledWhen", "activeWhen", "available"):
            for c in d.get(key) or [] if isinstance(d.get(key), list) else []:
                if "expr" not in c:
                    yield c.get("attr") or c.get("tag")


def texts(where, o):
    """Texts are English with a Dutch translation. Numbers, tags and `{object}` need none."""
    for d, _ in walk(o):
        for key in TEXTS:
            text = d.get(key)
            if isinstance(text, str) and re.search(r"[a-z]{2}", re.sub(r"\{\w+\}", "", text)) and not (d.get(f"{key}_i18n") or {}).get("nl"):
                err(where, f"`{key}` \"{text}\" has no {key}_i18n.nl")


def fresh():
    """The JSON files are what the scripts make."""
    names = ["demo-plant.json", "start-values.json", "demo-displays.json"]
    with tempfile.TemporaryDirectory() as tmp:
        for f in HERE.glob("*.py"):
            (Path(tmp) / f.name).write_bytes(f.read_bytes())
        for script in ("model.py", "displays.py"):
            subprocess.run([sys.executable, "-B", script], cwd=tmp, check=True)
        for n in names:
            if (Path(tmp) / n).read_bytes() != (HERE / n).read_bytes():
                err(n, "is not what the scripts make; run model.py and displays.py")


fresh()
plant, shown = load("demo-plant.json"), load("demo-displays.json")
start = load("start-values.json")["start_values"]
templates = {t["name"]: t for t in plant["templates"]}
objects = {i["name"]: i for i in plant["instances"]}
devices = {d["name"] for d in plant["devices"]}
documents = {(d["kind"], d["name"]): d["doc"] for d in shown["documents"]}


def chain(name):
    """A template and what it derives from, nearest first."""
    out = []
    while name:
        if name not in templates or name in out:
            err(name, "template does not exist, or derives from itself")
            break
        out.append(name)
        name = templates[name].get("parent")
    return out


def attributes(name):
    return {a["name"]: a for t in reversed(chain(name)) for a in templates[t].get("attributes", [])}


for kind, items in (("templates", templates), ("instances", objects)):
    if len(items) != len(plant[kind]):
        err(kind, "a name is used twice")
if len(documents) != len(shown["documents"]):
    err("documents", "a name is used twice")

# ---------------------------------------------------------------- templates
for name, t in templates.items():
    texts(name, t)
    have = attributes(name)
    for a in t.get("attributes", []):
        where = f"{name}.{a['name']}"
        if a.get("access") and not a.get("operate", {}).get("function"):
            err(where, "can be written, but has no operate.function")
        status = a.get("operate", {}).get("status")
        if status and status not in have:
            err(where, f"status `{status}` does not exist")
    for kind in ("IL", "RF"):
        numbers = sorted(int(m[1]) for m in (re.fullmatch(kind + r"(\d+)", a) for a in have) if m)
        if numbers != list(range(1, len(numbers) + 1)):
            err(name, f"{kind}1, {kind}2... must be without gaps; the faceplate stops at the first gap")
        if any(not have[f"{kind}{n}"].get("description") for n in numbers):
            err(name, f"every {kind} needs a description")

# ---------------------------------------------------------------- objects and addresses
used, tags = {}, set()
for name, i in objects.items():
    texts(name, i)
    if not i.get("description"):
        err(name, "has no description")
    if i.get("parent") and i["parent"] not in objects:
        err(name, f"parent `{i['parent']}` does not exist")
    if i.get("device") and i["device"] not in devices:
        err(name, f"device `{i['device']}` does not exist")
    for a in attributes(i["template"]).values():
        a = a | {k: v for k, v in (i.get("overrides") or {}).get(a["name"], {}).items() if v is not None}
        tag = f"{name}.{a['name']}"
        tags.add(tag)
        if not a.get("io"):
            continue
        try:
            io = re.sub(r"\{(\w+)(?:\+(\d+))?\}", lambda m: str(int(i["parameters"][m[1]]) + int(m[2] or 0)), a["io"])
        except (KeyError, ValueError):
            err(tag, f"the parameters of the object do not fill {a['io']}")
            continue
        m = re.fullmatch(r"DB(\d+)\.DB([XBWD])(\d+)(?:\.([0-7]))?", io)
        dt = a["data_type"]
        size = dt["STRING"] + 2 if isinstance(dt, dict) else SIZE.get(dt)
        letter = "B" if isinstance(dt, dict) else "XBW?D"[size] if size is not None else None
        if not m or m[2] != letter or (m[4] is not None) != (dt == "BOOL"):
            err(tag, f"address {io} does not fit {dt}")
            continue
        at = int(m[3])
        if at % 2 and dt not in ("BOOL", "BYTE", "CHAR"):
            err(tag, f"{io} must start at an even byte")
        bits = [at * 8 + int(m[4])] if m[4] else range(at * 8, (at + size) * 8)
        for b in bits:
            other = used.setdefault((i["device"], m[1], b), (io, tag))
            if other[0] != io:  # the same address twice is fine: the state of a phase is also on its tank
                err(tag, f"{io} overlaps {other[1]} ({other[0]})")
                break

for tag in start:
    if tag not in tags:
        err("start-values.json", f"`{tag}` does not exist")

# ---------------------------------------------------------------- displays
symbols = {n for k, n in documents if k == "symbol"}
# Built-in symbols, and names such as `Klep, per object instelbaar`: only known with the source next to it.
source = "".join(f.read_text(encoding="utf-8") for f in WEB.glob("hmi-*.js"))
themes = set(re.findall(r"\b([a-z_]+): '#", (WEB / "hmi-theme.js").read_text(encoding="utf-8"))) if source else set()

for (kind, name), doc in documents.items():
    where = f"{kind} `{name}`"
    texts(where, doc)
    raw = json.dumps(doc)
    for color in sorted(set(re.findall(r'"(#[0-9a-fA-F]{3,8})"', raw))):
        err(where, f"fixed color {color}; use a color of the theme")
    for color in sorted(set(re.findall(r'"@([a-z_]+)"', raw))) if themes else []:
        if color not in themes:
            err(where, f"@{color} is not in the theme")
    owners = doc.get("appliesTo", []) if kind == "faceplate" else [doc["template"]] if doc.get("template") else []
    if any(o not in templates for o in owners):
        err(where, "belongs to a template that does not exist")
        continue
    if owners:
        have = set.intersection(*(set(attributes(o)) for o in owners))
        wanted = set(conditions(doc))
        for d, _ in walk(doc):
            wanted |= {d.get(k) for k in ("attr", "stateAttr", "commandAttr")} | set(d.get("attrs") or [])
        for a in sorted(x for x in wanted if isinstance(x, str) and "." not in x and x not in have):
            err(where, f"attribute `{a}` does not exist")
    ids = [d["id"] for d, path in walk(doc) if "id" in d and path and path[-1] in ("elements", "controls", "shapes")]
    if len(ids) != len(set(ids)):
        err(where, "an id is used twice")
    if kind != "display":
        continue
    for e in doc["elements"]:
        w = f"{where} {e['id']}"
        if e["type"] == "symbol" and e["symbol"] not in symbols and source and f"'{e['symbol']}'" not in source:
            err(w, f"symbol `{e['symbol']}` does not exist")
        points = e.get("points") or [[e.get("x", 0), e.get("y", 0)], [e.get("x", 0) + e.get("w", 0), e.get("y", 0) + e.get("h", 0)]]
        if any(not (0 <= x <= doc["width"] and 0 <= y <= doc["height"]) for x, y in points):
            err(w, "is outside the display")

# ---------------------------------------------------------------- settings
on_faceplate = {d.get("attr") for d, _ in walk([v for (k, _), v in documents.items() if k == "faceplate"]) if d.get("type") == "setpoint"}
for name, t in templates.items():
    for a in t.get("attributes", []):
        if a.get("parameter") and a["name"] not in on_faceplate:
            err(f"{name}.{a['name']}", "is a parameter, but is on no faceplate")

for name in {i["template"] for i in objects.values()}:
    for a in attributes(name).values():
        if a.get("parameter"):
            for o in (n for n, i in objects.items() if i["template"] == name and f"{n}.{a['name']}" not in start):
                err(f"{o}.{a['name']}", "is a parameter without a value in start-values.json")

if "--bundle" in sys.argv and not errors:
    out = Path(sys.argv[sys.argv.index("--bundle") + 1])
    if out.resolve().parent == HERE:
        sys.exit("write the bundle outside this folder: everything in it is read as part of the plant")
    # /ide stores the step texts in the base language only.
    steps = [s for s in shown.get("step_texts", []) if s["lang"] == "en"]
    layouts = [n for k, n in documents if k == "layout"]
    visuals = sorted((d for d in shown["documents"] if d["kind"] != "layout"), key=lambda d: ["symbol", "faceplate", "display"].index(d["kind"]))
    out.write_text(json.dumps({"skipper": "export", "format": 1, **plant, "visuals": visuals, "step_texts": steps}, ensure_ascii=False), encoding="utf-8")
    print(f"{out}: without the layout ({', '.join(layouts)}), which the import button does not take")

print("\n".join(errors) or "no errors")
print(f"{len(templates)} templates, {len(objects)} objects, {len(tags)} tags, {len(documents)} documents, {len(errors)} errors")
sys.exit(bool(errors))

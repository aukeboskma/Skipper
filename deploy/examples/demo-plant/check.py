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
    names = ["demo-plant.json", "demo-displays.json"]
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
lists = {l["name"]: l["texts"] for l in shown.get("text_lists", [])}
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

# ---------------------------------------------------------------- texts
if len(lists) != len(shown.get("text_lists", [])):
    err("text_lists", "a name is used twice")
for name, by_number in lists.items():
    for no, by_lang in by_number.items():
        if not re.fullmatch(r"[1-9]\d{0,4}", no) or int(no) > 32767:
            err(f"list {name}", f"`{no}` is not a number from 1 to 32767")
        if not all(by_lang.get(l, "").strip() for l in ("en", "nl")):
            err(f"list {name}", f"{no} needs a text in en and nl")
        if any(len(t) > 200 for t in by_lang.values()):
            err(f"list {name}", f"{no} has more than 200 characters")
pointed = {a["text_list"] for t in templates.values() for a in t.get("attributes", []) if a.get("text_list")}
for i in objects.values():
    for a, own in (i.get("overrides") or {}).items():
        if own.get("text_list"):
            pointed.add(own["text_list"])
            if own["text_list"] not in lists:
                err(f"{i['name']}.{a}", f"list `{own['text_list']}` does not exist")
for name in sorted(set(lists) - pointed - set(templates) - set(objects)):
    err(f"list {name}", "is used by no attribute and is not the name of a template or an object")

# ---------------------------------------------------------------- templates
for name, t in templates.items():
    texts(name, t)
    have = attributes(name)
    for a in t.get("attributes", []):
        where = f"{name}.{a['name']}"
        if a.get("access") and not a.get("operate", {}).get("function"):
            err(where, "can be written, but has no operate.function")
        if a.get("text_list") and a["text_list"] not in lists:
            err(where, f"list `{a['text_list']}` does not exist")
        status = a.get("operate", {}).get("status")
        if status and status not in have:
            err(where, f"status `{status}` does not exist")
    for kind in ("IL", "RF"):
        numbers = sorted(int(m[1]) for m in (re.fullmatch(kind + r"(\d+)", a) for a in have) if m)
        if numbers != list(range(1, len(numbers) + 1)):
            err(name, f"{kind}1, {kind}2... must be without gaps; the faceplate stops at the first gap")
        for n in numbers:
            text = have.get(f"{kind}{n}_Text")
            if not text or text.get("text_list") not in lists:
                err(name, f"{kind}{n} needs {kind}{n}_Text with a text_list that exists")
            elif text.get("sim_start") != "0" and text.get("sim_start") not in lists[text["text_list"]]:
                err(name, f"{kind}{n}_Text: `{text.get('sim_start')}` is not in list {text['text_list']}")

# ---------------------------------------------------------------- activation matrices
for name, i in objects.items():
    for a, rows in (i.get("activation") or {}).items():
        have = attributes(i["template"])
        used = (i.get("overrides") or {}).get(a, {}).get("text_list") or have.get(a, {}).get("text_list") or i["template"]
        for r in rows:
            if r["tag"].split(".")[0] not in objects:
                err(name, f"activation: `{r['tag']}` does not exist")
            for no in r.get("on", []) + r.get("sometimes", []):
                if str(no) not in lists.get(used, {}):
                    err(name, f"activation: {r['tag']} has step {no}, which is not in list {used}")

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
    for extra in set(i.get("overrides") or {}) - set(attributes(i["template"])):
        err(name, f"overrides `{extra}`, which does not exist")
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
# A choice can have buttons instead: at least two, with different values.
choices = {(d["attr"], json.dumps(d["value"])) for d, _ in walk([v for (k, _), v in documents.items() if k == "faceplate"])
           if "attr" in d and "value" in d and "text" in d}
for attr in {a for a, _ in choices}:
    if sum(a == attr for a, _ in choices) > 1:
        on_faceplate.add(attr)
for name, t in templates.items():
    for a in t.get("attributes", []):
        if a.get("parameter") and a["name"] not in on_faceplate:
            err(f"{name}.{a['name']}", "is a parameter, but is on no faceplate")

for name, i in objects.items():
    for a in attributes(i["template"]).values():
        start = (i.get("overrides") or {}).get(a["name"], {}).get("sim_start") or a.get("sim_start")
        if a.get("parameter") and not start:
            err(f"{name}.{a['name']}", "is a parameter without a sim_start")

if "--bundle" in sys.argv and not errors:
    out = Path(sys.argv[sys.argv.index("--bundle") + 1])
    if out.resolve().parent == HERE:
        sys.exit("write the bundle outside this folder: everything in it is read as part of the plant")
    layouts = [n for k, n in documents if k == "layout"]
    visuals = sorted((d for d in shown["documents"] if d["kind"] != "layout"), key=lambda d: ["symbol", "faceplate", "display"].index(d["kind"]))
    out.write_text(json.dumps({"skipper": "export", "format": 1, **plant, "visuals": visuals, "text_lists": shown.get("text_lists", [])}, ensure_ascii=False), encoding="utf-8")
    print(f"{out}: without the layout ({', '.join(layouts)}), which the import button does not take")

print("\n".join(errors) or "no errors")
print(f"{len(templates)} templates, {len(objects)} objects, {len(tags)} tags, {len(documents)} documents, {len(errors)} errors")
sys.exit(bool(errors))

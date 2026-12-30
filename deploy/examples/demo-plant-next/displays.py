"""The displays of the new demo plant: writes demo-displays.json (see README.md)."""

from model import STEP_TEXTS, nl, write


def label(text, dutch, **more):
    return {"label": text, "label_i18n": nl(dutch), **more}


def tab(title, dutch, *controls):
    """A tab of a faceplate; every control gets an id."""
    key = title.lower().replace(" ", "_")
    return {"title": title, "title_i18n": nl(dutch), "controls": [{"id": f"{key}_{n}", **c} for n, c in enumerate(controls, 1)]}


def value(text, dutch, attr, decimals=1, **more):
    return label(text, dutch, type="value", attr=attr, decimals=decimals, **more)


def setting(text, dutch, attr, low, high):
    return label(text, dutch, type="setpoint", attr=attr, min=low, max=high, decimals=0)


def heading(text, dutch):
    return {"type": "text", "text": text, "text_i18n": nl(dutch)}


TANK = {
    "title": "{object}", "appliesTo": ["Demo_Tank"], "tabs": True, "width": 760, "sections": [
        tab("Overview", "Overzicht",
            value("Level", "Niveau", "Level", big=True), value("Volume", "Volume", "Volume", 0), value("Temperature", "Temperatuur", "Temp")),
        # All objects below the tank that derive from Demo_Phase, with their commands and conditions.
        tab("Phases", "Fasen", {"type": "unitboard", "phaseTemplate": "Demo_Phase"}),
        tab("Parameters", "Parameters",
            heading("Fill", "Vullen"),
            setting("Stop at", "Stop bij", "Fill_MaxLevel", 10, 95), setting("To drain", "Naar riool", "Fill_DrainTime", 0, 120),
            heading("Empty", "Legen"),
            setting("Empty delay", "Leegvertraging", "Empt_EmptyDelay", 0, 300), setting("Flush", "Naspoelen", "Empt_FlushAmount", 0, 1000)),
        tab("Alarms", "Alarmen", {"type": "alarms", "children": True}),
        tab("Trend", "Trend", {"type": "trend", "inline": True, "attrs": ["Level", "Temp"], "span_s": 3600}),
        tab("Notes", "Notities", {"type": "notes"}),
    ],
}  # fmt: skip

INTAKE = {
    "title": "P&ID intake", "title_i18n": nl("P&ID ontvangst"), "area": "Demo", "order": 2, "home": True, "width": 1920, "height": 856,
    "background": "@background", "crossings": "gap",
    "layers": [{"id": "pipes", "name": "Pipes"}, {"id": "eq", "name": "Equipment"}, {"id": "val", "name": "Values", "operator": True}],
    "elements": [
        {"id": "e1", "type": "symbol", "layer": "eq", "symbol": "Tank bolle bodem", "object": "TA100100", "x": 400, "y": 200, "w": 150, "h": 290,
         "faceplate": "Demo tank", "attrMap": {"Niveau": "Level"}, "label": {"pos": "above", "bold": True, "size": 16}},
        {"id": "e2", "type": "value", "layer": "val", "tag": "TA100100.Level", "x": 570, "y": 260, "w": 110, "h": 30, "size": 17, "decimals": 1},
    ],
}  # fmt: skip

LAYOUT = {"title": "Demo plant", "title_i18n": nl("Demofabriek"), "default": True, "width": 1920, "height": 1000, "areas": []}

if __name__ == "__main__":
    write("demo-displays.json", {"documents": [
        {"kind": "faceplate", "name": "Demo tank", "doc": TANK},
        {"kind": "display", "name": "Demo intake", "doc": INTAKE},
        {"kind": "layout", "name": "Demo", "doc": LAYOUT},
    ], "step_texts": STEP_TEXTS})  # fmt: skip

"""Shared faceplate controls."""

from common import nl
from model import LISTS


def label(en, dutch, **fields):
    return {"label": en, "label_i18n": nl(dutch), **fields}


def caption(en, dutch, **fields):
    return {"text": en, "text_i18n": nl(dutch), **fields}


def tab(en, dutch, *controls):
    key = en.lower().replace(" ", "_")
    return {"title": en, "title_i18n": nl(dutch),
            "controls": [{"id": f"{key}_{i}", **c} for i, c in enumerate(controls, 1)]}


def val(name, en, dutch, decimals=0, **more):
    return label(en, dutch, type="value", attr=name, decimals=decimals, **more)


def setting(s):
    return label(s.en, s.dutch, type="setpoint", attr=s.name, min=s.low, max=s.high, decimals=s.decimals)


def case(expr, en, dutch, color=None):
    return caption(en, dutch, when=[{"expr": expr}] if expr else [], **({"color": color} if color else {}))


def state(en, dutch, *rules):
    return label(en, dutch, type="state", map=list(rules))


def heading(en, dutch):
    return caption(en, dutch, type="text")


def trend(attrs, **more):
    return tab("Trend", "Trend", {"type": "trend", "inline": True, "attrs": attrs, "span_s": 3600, **more})


def alarms(children=False):
    return tab("Alarms", "Alarmen", {"type": "alarms", "children": children})


def parameter(s):
    if s.listing == "Demo_Programs":
        options = {0: ("Off", "Uit"), **LISTS[s.listing]}
    elif s.name in ("Agit_Auto", "Invert"):
        options = {1: ("On", "Aan"), 0: ("Off", "Uit")}
    else:
        return setting(s)
    return buttons(s.en, s.dutch, *(
        caption(en, dutch, attr=s.name, value=no, confirm=True,
                activeWhen=[{"attr": s.name, "op": "==", "value": no}])
        for no, (en, dutch) in options.items()
    )) | {"id": "select_" + s.name}


def settings_tab(items):
    return tab("Parameters", "Parameters", *(s if isinstance(s, dict) else parameter(s) for s in items))


def button(name, value, en, dutch, expr):
    return caption(en, dutch, attr=name, value=value, enabledWhen=[{"expr": expr}])


def buttons(en, dutch, *items):
    return label(en, dutch, type="buttons", buttons=list(items))

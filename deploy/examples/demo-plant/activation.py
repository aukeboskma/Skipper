"""The activation matrices: which valves and motors are on in which step of a program.

The demo PLC reads them too, so a step switches on what is here and nothing else. A step has the number of its text list.
`on` is always on in that step, `sometimes` depends on the route or on a condition.
"""


def row(tag, on="", sometimes=""):
    """Steps as text: "1-3 5"."""
    def steps(text):
        out = []
        for part in text.split():
            first, _, last = part.partition("-")
            out += range(int(first), int(last or first) + 1)
        return out
    return {"tag": tag} | {k: steps(v) for k, v in (("on", on), ("sometimes", sometimes)) if v}


LINE = {
    "PL100001_Unload": [row("PV100001", "2 3"), row("PU100010", "2 3"), row("PV100031", "3")],
    "PL100002_Unload": [row("PV100002", "2 3"), row("PU100011", "2 3")],
    "WW150100_Start": [row("PU150120", "1-3"), row("PU150200", "2 3")],
    "WW150100_Ster": [row("PU150120", "1-3"), row("PU150200", "1-3")],
    "WW150100_Water": [row("PU150120", "1-3")],
    "WW150100_Prod": [row("PU150120", "1-6"), row("PU150200", "1-6"), row("PU100050", sometimes="1-5"),
                      row("PV150220", sometimes="1-5"), row("PV150190", sometimes="5")],
    "SE160100_Spin": [row("MO160101", "2 3")],
    "SE160100_Separate": [row("MO160101", "1-4"), row("PU160130", sometimes="1-3"), row("PV160121", sometimes="2 3")],
    "SE160100_Flush": [row("MO160101", "1-3")],
    "DL200100_Deliver": [row("HV200040", "1-3"), row("PU200010", "2 3")],
    "TA400200_Dose": [row("PU400201", "2")],
    "TA400300_Dose": [row("PU400301", "2")],
    "CI400100_Prepare": [row("PU400201", "2 3"), row("PU400301", "2 3")],
    "CI400100_Circuit1": [row("PU400501", "1-7"), row("PU400502", "1-7")],
    "CI400100_Circuit2": [row("PU400601", "1-7"), row("PU400602", "1-7")],
    "UT450100_Ice": [row("PU450101", "1-3")],
    "UT450100_Air": [row("MO450301", "1 2")],
}
# The pumps of whichever circuit washes this unit.
CIRCUITS = [row(f"PU400{n}", sometimes="1-6") for n in ("501", "502", "601", "602")]
# Tank by tank, because the steps of a tank can have their own numbers: inlet, and outlet.
FILL = {"TA100200": "1 2 5", "TA160200": "2 3"}
EMPTY = {"TA160200": "1-5", "TA200100": "2"}


def tank(name, phase):
    stem = name[2:6]
    if phase == "Fill":
        # A raw milk tank has an inlet for each bay.
        inlets = [f"PV{stem}01", f"PV{stem}12"] if name.startswith("TA10") else [f"PV{stem}01"]
        kind = "sometimes" if len(inlets) > 1 else "on"
        return [row(tag, **{kind: FILL.get(name, "1-3")}) for tag in inlets]
    return {
        "Empt": [row(f"PV{stem}02", EMPTY.get(name, "1 2"))],
        "Agit": [row(f"RW{stem}03", "1-3 5")],
        "Cool": [row(f"PV{stem}09", "1 2")],
        "CIP": [row(f"PV{stem}04", "1-5"), row(f"PV{stem}05", "1-6"), *CIRCUITS],
    }.get(phase, [])


def activation(name, unit, phase, tanks):
    """The matrix of the object of one phase, or None."""
    rows = tank(unit, phase) if unit in tanks else CIRCUITS if phase == "CIP" else LINE.get(name)
    return {"StepNo": rows} if rows else None

"""The objects of the new demo plant: writes demo-plant.json (see README.md).

This is a starting point with one tank. Everything in it was tried in Skipper: extend it, keep the way it works.
"""

import json
from pathlib import Path

HERE = Path(__file__).parent


def nl(text):
    return {"nl": text}


def attr(name, data_type, at, text, dutch, **more):
    """An attribute; `at` is the byte in the struct, or (byte, bit) for a BOOL."""
    letter = {"BOOL": "X", "INT": "W", "D_INT": "D", "REAL": "D"}[data_type]
    byte, bit = at if isinstance(at, tuple) else (at, None)
    place = "{base}" if byte == 0 else f"{{base+{byte}}}"
    io = f"DB{{db}}.DB{letter}{place}" + (f".{bit}" if bit is not None else "")
    return {"name": name, "data_type": data_type, "io": io, "description": text, "description_i18n": nl(dutch), **more}


def parameter(name, at, unit, text, dutch):
    """A setting that a supervisor may change. Its limits are in the faceplate, its start value is with the object."""
    return attr(name, "REAL", at, text, dutch, unit=unit, parameter=True, access="read_write",
                operate={"function": "parameter.write", "confirm": "confirm"})  # fmt: skip


def alarm(name, priority, message, dutch, condition=None):
    return {"name": name, "condition": condition or {"op": "equals", "value": True}, "priority": priority,
            "message": message, "message_i18n": nl(dutch)}  # fmt: skip


# ---------------------------------------------------------------- texts
# The PLC only sends numbers; the texts are in lists (docs/text-lists.md). One list has every reason why something may
# not start or stops, so that the same reason has the same number and the same text everywhere. 0 = not in use.
CONDITIONS = "Demo_Conditions"
REASONS = {
    101: ("Tank is not clean", "Tank is niet schoon"),
    102: ("Tank is full", "Tank is vol"),
    103: ("Tank is empty", "Tank is leeg"),
    104: ("Highest level reached", "Hoogste niveau bereikt"),
    105: ("Manway open", "Mangat open"),
    106: ("Product not released", "Product niet vrijgegeven"),
    201: ("Filling is running", "Vullen loopt"),
    202: ("Emptying is running", "Legen loopt"),
    203: ("Cleaning is running", "Reiniging loopt"),
    301: ("Inlet valve fault", "Storing inlaatklep"),
    302: ("Outlet valve fault", "Storing uitlaatklep"),
    303: ("Outlet pump fault", "Storing uitlaatpomp"),
    401: ("Source not available", "Bron niet beschikbaar"),
    402: ("Destination not available", "Bestemming niet beschikbaar"),
}
# The steps of a phase are in a list with the name of its template. The built-in simulation stays at step 1.
STEPS = {
    "Demo_Phase_Fill": {1: ("Open the route", "Route openen"), 2: ("First product to drain", "Eerste product naar riool"),
                        3: ("Fill", "Vullen"), 4: ("Flush the line", "Leiding naspoelen")},
    # The second tank has another program: its own numbers and texts. See `steps` of tank().
    "Demo_Fill_Slow": {1: ("Open the inlet", "Inlaat openen"), 2: ("Fill slowly", "Langzaam vullen"), 5: ("Fill", "Vullen"),
                       8: ("Drain the line", "Leiding leeg laten lopen")},
    "Demo_Phase_Empty": {1: ("Open the route", "Route openen"), 2: ("Empty", "Legen"), 3: ("Flush the line", "Leiding naspoelen")},
}  # fmt: skip
TEXT_LISTS = [
    {"name": name, "texts": {str(no): {"en": en, "nl": dutch} for no, (en, dutch) in sorted(texts.items())}}
    for name, texts in {CONDITIONS: REASONS, **STEPS}.items()
]

# ---------------------------------------------------------------- phases
# A phase has an object of its own, `<tank>_<phase>`, below the tank. The struct is 96 bytes.
PHASE_SIZE = 96
PHASE = {
    "name": "Demo_Phase", "level": "equipment_module", "parameters": ["db", "base"],
    "description": "Base: phase of a unit", "description_i18n": nl("Basis: fase van een unit"), "attributes": [
        attr("State", "INT", 0, "State", "Toestand", historize=True, role="state"),
        attr("StepNo", "INT", 2, "Step", "Stap", historize=True, role="state"),
        attr("C", "D_INT", 4, "Command", "Commando", access="read_write",
             operate={"function": "phase.command", "confirm": "none", "status": "State"}),
        attr("RemTime", "INT", 8, "Time left in the step", "Resterende tijd in de stap", unit="s"),
        attr("Reason", "INT", 10, "What last changed the state", "Wat de toestand het laatst veranderde", text_list=CONDITIONS, historize=True),
        attr("RemAmount", "REAL", 12, "Amount left", "Resterende hoeveelheid", unit="l"),
        attr("IL", "BOOL", (16, 0), "Interlocked: cannot start", "Vergrendeld: kan niet starten", scan_group="fast"),
        attr("RF", "BOOL", (16, 1), "Running fault: goes to held", "Running fault: gaat naar held", scan_group="fast", historize=True,
             alarms=[alarm("RF", 300, "Phase stopped by a running fault", "Fase gestopt door een running fault")]),
    ],
}  # fmt: skip


def phase_template(name, text, dutch, interlocks, running_faults):
    """A phase with its conditions, given as numbers from REASONS.

    A condition is a bit, true = blocks (`IL1`... from byte 20, `RF1`... from byte 24), and the number of its text
    (`IL1_Text`... from byte 32, `RF1_Text`... from byte 64). `sim_start` is what the simulated PLC sends as number.
    """
    conditions = []
    for kind, bit_at, text_at, numbers, en, nl_text in (
        ("IL", 20, 32, interlocks, "Interlock", "Vergrendeling"),
        ("RF", 24, 64, running_faults, "Running fault", "Running fault"),
    ):
        assert len(numbers) <= 16, f"{name}: there is room for 16"
        for n, number in enumerate(numbers):
            conditions += [
                attr(f"{kind}{n + 1}", "BOOL", (bit_at + n // 8, n % 8), f"{en} {n + 1}", f"{nl_text} {n + 1}", scan_group="fast", historize=True),
                attr(f"{kind}{n + 1}_Text", "INT", text_at + 2 * n, f"Text of {en.lower()} {n + 1}", f"Tekst van {nl_text.lower()} {n + 1}",
                     text_list=CONDITIONS, sim_start=str(number)),
            ]  # fmt: skip
    return {"name": name, "level": "equipment_module", "parent": "Demo_Phase", "description": text,
            "description_i18n": nl(dutch), "attributes": conditions}  # fmt: skip


FILL = phase_template("Demo_Phase_Fill", "Fill", "Vullen", [101, 203, 202, 102], [301, 104, 105, 401])
EMPTY = phase_template("Demo_Phase_Empty", "Empty", "Legen", [203, 201, 103, 106], [302, 303, 402])

# ---------------------------------------------------------------- tank
# One data block per tank: status 0-99, settings 100-299, phases from 300.
PHASES_AT = {"Fill": 300, "Empt": 300 + PHASE_SIZE}


def alias(phase, attribute, data_type, offset, text, dutch, **more):
    """The state of a phase, readable on the tank itself: the same address as in the object of the phase."""
    return attr(f"{phase}_{attribute}", data_type, PHASES_AT[phase] + offset, text, dutch, **more)


TANK = {
    "name": "Demo_Tank", "level": "unit", "parameters": ["db", "base"],
    "description": "Tank with phases", "description_i18n": nl("Tank met fases"), "attributes": [
        attr("Level", "REAL", 0, "Level", "Niveau", unit="%", historize=True, log_deadband=0.2, role="analog",
             alarms=[alarm("HIGH", 500, "Level high: {value} %", "Niveau hoog: {value} %", {"op": "above", "limit": 92})]),
        attr("Volume", "REAL", 4, "Volume", "Volume", unit="l", role="analog"),
        attr("Temp", "REAL", 8, "Temperature", "Temperatuur", unit="°C", historize=True, log_deadband=0.1, role="analog"),
        attr("ManwayOpen", "BOOL", (12, 0), "Manway open", "Mangat open", historize=True,
             alarms=[alarm("MANWAY", 300, "Manway open", "Mangat open")]),
        attr("AnyPhaseRunning", "BOOL", (12, 1), "A phase is running", "Er loopt een fase"),
        attr("AnyPhaseHeld", "BOOL", (12, 2), "A phase is held", "Er staat een fase in held", historize=True),
        alias("Fill", "State", "INT", 0, "State of filling", "Toestand vullen"),
        alias("Fill", "C", "D_INT", 4, "Command to filling", "Commando naar vullen")
        | {"access": "read_write", "operate": {"function": "phase.command", "confirm": "none", "status": "Fill_State"}},
        alias("Fill", "StepNo", "INT", 2, "Step of filling", "Stap vullen", historize=True, role="state", text_list="Demo_Phase_Fill"),
        alias("Empt", "State", "INT", 0, "State of emptying", "Toestand legen"),
        alias("Empt", "C", "D_INT", 4, "Command to emptying", "Commando naar legen")
        | {"access": "read_write", "operate": {"function": "phase.command", "confirm": "none", "status": "Empt_State"}},
        alias("Empt", "StepNo", "INT", 2, "Step of emptying", "Stap legen", historize=True, role="state", text_list="Demo_Phase_Empty"),
        parameter("Fill_MaxLevel", 100, "%", "Stop filling at", "Stop met vullen bij"),
        parameter("Fill_DrainTime", 104, "s", "First product to drain", "Eerste product naar riool"),
        parameter("Empt_EmptyDelay", 108, "s", "Empty after low level for", "Leeg na laag niveau gedurende"),
        parameter("Empt_FlushAmount", 112, "l", "Flush the line with", "Leiding naspoelen met"),
    ],
}  # fmt: skip

# ---------------------------------------------------------------- objects
AREA = {"name": "Demo_Area", "level": "area", "parameters": [], "attributes": [],
        "description": "Part of the demo plant", "description_i18n": nl("Deel van de demofabriek")}  # fmt: skip
DEVICES = [{"name": "PLC1", "kind": "s7", "address": "127.0.0.1:10103", "rack": 0, "slot": 2, "scan_groups": {"default": 1000, "fast": 500}}]
INSTANCES = [{"name": "Intake", "template": "Demo_Area", "description": "Raw milk intake", "description_i18n": nl("Ontvangst rauwe melk")}]


def tank(name, area, plc, db, text, dutch, start, steps=None):
    """`start`: what the simulated PLC starts with. Every setting needs a value.

    `steps`: per phase another list of STEPS, for a tank whose program numbers its steps differently. Only that list
    counts then, on the phase and on the tank, so a text of the template never shows for a number that means something else.
    """
    steps = steps or {}

    def add(object_name, template, parent, base, en, dutch_text, **more):
        INSTANCES.append({"name": object_name, "template": template, "parent": parent, "device": plc, "description": en,
                          "description_i18n": nl(dutch_text), "parameters": {"db": str(db), "base": str(base)}, **more})  # fmt: skip

    add(name, "Demo_Tank", area, 0, text, dutch, overrides={
        **{k: {"sim_start": str(v)} for k, v in start.items()},
        **{f"{phase}_StepNo": {"text_list": own} for phase, own in steps.items()},
    })
    for template, key in ((FILL, "Fill"), (EMPTY, "Empt")):
        add(f"{name}_{key}", template["name"], name, PHASES_AT[key], template["description"], template["description_i18n"]["nl"],
            **({"overrides": {"StepNo": {"text_list": steps[key]}}} if key in steps else {}))  # fmt: skip


tank("TA100100", "Intake", "PLC1", 101, "Raw milk tank 1", "Rauwemelktank 1",
     {"Level": 35, "Temp": 5.2, "Fill_MaxLevel": 90, "Fill_DrainTime": 12, "Empt_EmptyDelay": 20, "Empt_FlushAmount": 150})  # fmt: skip
tank("TA100200", "Intake", "PLC1", 102, "Raw milk tank 2", "Rauwemelktank 2",
     {"Level": 60, "Temp": 4.8, "Fill_MaxLevel": 85, "Fill_DrainTime": 20, "Empt_EmptyDelay": 30, "Empt_FlushAmount": 200},
     steps={"Fill": "Demo_Fill_Slow"})  # fmt: skip


def write(name, value):
    (HERE / name).write_text(json.dumps(value, indent=1, ensure_ascii=False) + "\n", encoding="utf-8")


if __name__ == "__main__":
    write("demo-plant.json", {"templates": [AREA, PHASE, FILL, EMPTY, TANK], "instances": INSTANCES, "devices": DEVICES})

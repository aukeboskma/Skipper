"""The objects of the new demo plant: writes demo-plant.json and start-values.json (see README.md).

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
    """A setting that a supervisor may change. Its limits are in the faceplate."""
    return attr(name, "REAL", at, text, dutch, unit=unit, parameter=True, access="read_write",
                operate={"function": "parameter.write", "confirm": "confirm"})  # fmt: skip


def alarm(name, priority, message, dutch, condition=None):
    return {"name": name, "condition": condition or {"op": "equals", "value": True}, "priority": priority,
            "message": message, "message_i18n": nl(dutch)}  # fmt: skip


# ---------------------------------------------------------------- phases
# A phase has an object of its own, `<tank>_<phase>`, below the tank. The struct is 32 bytes.
PHASE_SIZE = 32
PHASE = {
    "name": "Demo_Phase", "level": "equipment_module", "parameters": ["db", "base"],
    "description": "Base: phase of a unit", "description_i18n": nl("Basis: fase van een unit"), "attributes": [
        attr("State", "INT", 0, "State", "Toestand", historize=True, role="state"),
        attr("StepNo", "INT", 2, "Step", "Stap", historize=True, role="state"),
        attr("C", "D_INT", 4, "Command", "Commando", access="read_write",
             operate={"function": "phase.command", "confirm": "none", "status": "State"}),
        attr("RemTime", "INT", 8, "Time left in the step", "Resterende tijd in de stap", unit="s"),
        attr("Reason", "INT", 10, "What last changed the state", "Wat de toestand het laatst veranderde"),
        attr("RemAmount", "REAL", 12, "Amount left", "Resterende hoeveelheid", unit="l"),
        attr("IL", "BOOL", (16, 0), "Interlocked: cannot start", "Vergrendeld: kan niet starten", scan_group="fast"),
        attr("RF", "BOOL", (16, 1), "Running fault: goes to held", "Running fault: gaat naar held", scan_group="fast", historize=True,
             alarms=[alarm("RF", 300, "Phase stopped by a running fault", "Fase gestopt door een running fault")]),
    ],
}  # fmt: skip


def phase_template(name, text, dutch, interlocks, running_faults):
    """A phase with its conditions: `IL1`, `IL2`... from byte 20, `RF1`, `RF2`... from byte 24. True = blocks."""
    conditions = [
        attr(f"{kind}{n + 1}", "BOOL", (byte + n // 8, n % 8), en, dutch_text, scan_group="fast")
        for kind, byte, texts in (("IL", 20, interlocks), ("RF", 24, running_faults))
        for n, (en, dutch_text) in enumerate(texts)
    ]
    return {"name": name, "level": "equipment_module", "parent": "Demo_Phase", "description": text,
            "description_i18n": nl(dutch), "attributes": conditions}  # fmt: skip


FILL = phase_template("Demo_Phase_Fill", "Fill", "Vullen", [
    ("Tank is not clean", "Tank is niet schoon"),
    ("Cleaning is running", "Reiniging loopt"),
    ("Emptying is running", "Legen loopt"),
    ("Tank is full", "Tank is vol"),
], [
    ("Inlet valve fault", "Storing inlaatklep"),
    ("Highest level reached", "Hoogste niveau bereikt"),
    ("Manway open", "Mangat open"),
    ("Source not available", "Bron niet beschikbaar"),
])  # fmt: skip
EMPTY = phase_template("Demo_Phase_Empty", "Empty", "Legen", [
    ("Cleaning is running", "Reiniging loopt"),
    ("Filling is running", "Vullen loopt"),
    ("Tank is empty", "Tank is leeg"),
    ("Product not released", "Product niet vrijgegeven"),
], [
    ("Outlet valve fault", "Storing uitlaatklep"),
    ("Outlet pump fault", "Storing uitlaatpomp"),
    ("Destination not available", "Bestemming niet beschikbaar"),
])  # fmt: skip

# ---------------------------------------------------------------- tank
# One data block per tank: status 0-99, settings 100-299, phases from 300.
PHASES_AT = {"Fill": 300, "Empt": 332}


def alias(phase, attribute, data_type, offset, text, dutch):
    """The state of a phase, readable on the tank itself: the same address as in the object of the phase."""
    return attr(f"{phase}_{attribute}", data_type, PHASES_AT[phase] + offset, text, dutch)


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
        alias("Fill", "StepNo", "INT", 2, "Step of filling", "Stap vullen"),
        alias("Empt", "State", "INT", 0, "State of emptying", "Toestand legen"),
        alias("Empt", "C", "D_INT", 4, "Command to emptying", "Commando naar legen")
        | {"access": "read_write", "operate": {"function": "phase.command", "confirm": "none", "status": "Empt_State"}},
        alias("Empt", "StepNo", "INT", 2, "Step of emptying", "Stap legen"),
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
START = {}


def tank(name, area, plc, db, text, dutch, start):
    def add(object_name, template, parent, base, en, dutch_text):
        INSTANCES.append({"name": object_name, "template": template, "parent": parent, "device": plc, "description": en,
                          "description_i18n": nl(dutch_text), "parameters": {"db": str(db), "base": str(base)}})  # fmt: skip

    add(name, "Demo_Tank", area, 0, text, dutch)
    for template, key in ((FILL, "Fill"), (EMPTY, "Empt")):
        add(f"{name}_{key}", template["name"], name, PHASES_AT[key], template["description"], template["description_i18n"]["nl"])
    START.update({f"{name}.{k}": v for k, v in start.items()})


tank("TA100100", "Intake", "PLC1", 101, "Raw milk tank 1", "Rauwemelktank 1",
     {"Level": 35, "Temp": 5.2, "Fill_MaxLevel": 90, "Fill_DrainTime": 12, "Empt_EmptyDelay": 20, "Empt_FlushAmount": 150})  # fmt: skip


# Texts of the steps, in English and Dutch. Scope = the template of the phase, or of the tank for its own copy.
STEPS = {
    "Demo_Phase_Fill": [(10, "Open the route", "Route openen"), (20, "First product to drain", "Eerste product naar riool"), (30, "Fill", "Vullen"), (40, "Flush the line", "Leiding naspoelen")],
    "Demo_Phase_Empty": [(10, "Open the route", "Route openen"), (20, "Empty", "Legen"), (30, "Flush the line", "Leiding naspoelen")],
}  # fmt: skip
STEP_TEXTS = [
    {"scope": scope, "step_no": no, "lang": lang, "text": text}
    for scope, steps in STEPS.items()
    for no, en, dutch in steps
    for lang, text in (("en", en), ("nl", dutch))
]


def write(name, value):
    (HERE / name).write_text(json.dumps(value, indent=1, ensure_ascii=False) + "\n", encoding="utf-8")


if __name__ == "__main__":
    write("demo-plant.json", {"templates": [AREA, PHASE, FILL, EMPTY, TANK], "instances": INSTANCES, "devices": DEVICES})
    write("start-values.json", {"start_values": START})

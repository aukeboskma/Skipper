"""Generate demo-plant.json. Each tank has a DB, each control module a slot in a section DB."""

import json
from pathlib import Path

from activation import activation
from common import CONDITIONS, alarm, attr, condition_fields, nl, starts
from process import AREAS, GROUPS, PROGRAMS, SETPOINTS, plc
from units import READINGS, TANKS, UNITS
from transfers import TRANSFER, transfers
from devices import MODULES
from inventory import equipment
from settings import SAMPLES, SETTINGS

HERE = Path(__file__).parent

# Stable PLC text numbers. 1xx vessel, 2xx phase, 3xx equipment, 4xx route, 5xx CIP, 6xx sample.
REASONS = {
    101: ("Tank is not clean", "Tank is niet schoon"),
    102: ("Tank is full", "Tank is vol"),
    103: ("Tank is empty", "Tank is leeg"),
    104: ("Highest level reached", "Hoogste niveau bereikt"),
    105: ("Manway open", "Mangat open"),
    106: ("Product not released", "Product niet vrijgegeven"),
    107: ("Clean time expired", "Schoontijd verlopen"),
    108: ("Different product in tank", "Ander product in tank"),
    109: ("Level too low to mix", "Niveau te laag om te roeren"),
    110: ("Tank is not empty", "Tank is niet leeg"),
    111: ("Maximum cooling time exceeded", "Maximale koeltijd verstreken"),
    112: ("Product age limit reached", "Maximale producttijd bereikt"),
    201: ("Filling is running", "Vullen loopt"),
    202: ("Emptying is running", "Legen loopt"),
    203: ("Cleaning is running", "Reiniging loopt"),
    204: ("Maintenance lock active", "Onderhoud actief"),
    205: ("Another phase is active", "Andere fase actief"),
    301: ("Inlet valve fault", "Storing inlaatklep"),
    302: ("Outlet valve fault", "Storing uitlaatklep"),
    303: ("Outlet pump fault", "Storing uitlaatpomp"),
    304: ("Intake pump fault", "Storing ontvangstpomp"),
    305: ("Agitator fault", "Storing roerwerk"),
    306: ("Agitator unavailable", "Roerwerk niet beschikbaar"),
    307: ("Agitator below requested speed", "Roerwerk haalt toerental niet"),
    308: ("Cooling valve fault", "Storing koelklep"),
    309: ("Temperature signal unreliable", "Temperatuurmeting onbetrouwbaar"),
    310: ("Level signal unreliable", "Niveaumeting onbetrouwbaar"),
    311: ("Emergency stop active", "Noodstop actief"),
    312: ("Flow signal unreliable", "Debietmeting onbetrouwbaar"),
    313: ("Local isolator off", "Werkschakelaar uit"),
    314: ("Reserved by a phase", "In gebruik door een fase"),
    315: ("Product pump fault", "Storing productpomp"),
    316: ("Holding temperature low", "Houdtemperatuur te laag"),
    317: ("Pressure difference low", "Drukverschil te laag"),
    318: ("Diversion valve fault", "Storing omloopklep"),
    319: ("Bowl drive fault", "Storing trommelaandrijving"),
    320: ("Heater fault", "Storing verwarmer"),
    321: ("Dosing pump fault", "Storing doseerpomp"),
    322: ("Conductivity signal unreliable", "Geleiding onbetrouwbaar"),
    323: ("Bowl speed too low", "Trommel te langzaam"),
    324: ("Fat signal unreliable", "Vetmeting onbetrouwbaar"),
    325: ("Ice water pump fault", "Storing ijswaterpomp"),
    326: ("Steam valve fault", "Storing stoomklep"),
    327: ("Pressure too low", "Druk te laag"),
    328: ("Compressor fault", "Storing compressor"),
    329: ("Transfer pump fault", "Storing transportpomp"),
    330: ("Route valve fault", "Storing routeklep"),
    401: ("Source not available", "Bron niet beschikbaar"),
    402: ("Destination not available", "Bestemming niet beschikbaar"),
    403: ("No flow", "Geen debiet"),
    404: ("No ice water", "Geen ijswater"),
    405: ("No steam", "Geen stoom"),
    406: ("Hose not connected", "Slang niet aangesloten"),
    407: ("No water supply", "Geen watertoevoer"),
    408: ("No compressed air", "Geen perslucht"),
    409: ("Source lost", "Bron weggevallen"),
    410: ("Destination lost", "Bestemming weggevallen"),
    411: ("Destination full", "Bestemming vol"),
    412: ("Route occupied", "Route bezet"),
    501: ("Select a CIP program", "Kies een CIP-programma"),
    502: ("CIP circuit busy", "CIP-circuit bezet"),
    503: ("CIP return too cold", "CIP-retour te koud"),
    504: ("Conductivity too low", "Geleidbaarheid te laag"),
    505: ("CIP flow too low", "CIP-debiet te laag"),
    506: ("CIP valve fault", "Storing CIP-klep"),
    507: ("CIP pump fault", "Storing CIP-pomp"),
    508: ("CIP circuit lost", "CIP-circuit weggevallen"),
    601: ("Batch already released", "Batch al vrijgegeven"),
    602: ("Sample out of limits", "Monster buiten de grenzen"),
    603: ("Sample result overdue", "Uitslag te laat"),
}


def numbered(*rows):
    return dict(enumerate(rows, 1))


STEPS = {
    "Demo_Phase_Fill": numbered(
        ("Open the route", "Route openen"), ("First product to drain", "Eerste product naar riool"),
        ("Fill", "Vullen"), ("Flush the line", "Leiding naspoelen"), ("Drain the line", "Leiding uitlekken")),
    "Demo_Fill_Slow": {1: ("Open the inlet", "Inlaat openen"), 2: ("Fill slowly", "Langzaam vullen"),
                       5: ("Fill", "Vullen"), 8: ("Drain the line", "Leiding uitlekken")},
    "Demo_Cream_Fill": numbered(("Cool cream line", "Roomleiding koelen"), ("Open inlet", "Inlaat openen"),
                                 ("Fill gently", "Rustig vullen"), ("Clear line", "Leiding legen")),
    "Demo_Dispatch_Empty": numbered(("Check hose", "Slang controleren"), ("Start slowly", "Langzaam starten"),
                                     ("Load", "Laden"), ("Clear hose", "Slang legen")),
    "Demo_Phase_Empty": numbered(
        ("Open the route", "Route openen"), ("Empty", "Legen"), ("Rinse from above", "Van boven naspoelen"),
        ("Push product out", "Leiding leegduwen"), ("Drain the line", "Leiding uitlekken")),
    "Demo_Phase_Agit": numbered(
        ("Wait for level", "Wachten op niveau"), ("Low speed", "Laag toerental"), ("High speed", "Hoog toerental"),
        ("Pause", "Pauze"), ("Run on", "Nadraaien")),
    "Demo_Phase_Cool": numbered(("Cool down", "Koelen"), ("Maintain temperature", "Op temperatuur houden")),
    "Demo_Phase_CIP": numbered(
        ("Pre-rinse", "Voorspoelen"), ("Caustic wash", "Loog"), ("Intermediate rinse", "Tussenspoelen"),
        ("Acid wash", "Zuur"), ("Final rinse", "Naspoelen"), ("Drain", "Uitlekken")),
    "Demo_Phase_QC": numbered(
        ("Mix using Agit", "Homogeen roeren via Agit"), ("Take sample", "Monster nemen"),
        ("Wait for results", "Wachten op uitslag"), ("Assess sample", "Monster beoordelen"),
        ("Released", "Vrijgegeven"), ("Rejected", "Afgekeurd")),
    "Demo_Phase_Maint": numbered(("Locked for maintenance", "Vergrendeld voor onderhoud")),
}

LISTS = {
    CONDITIONS: REASONS, **STEPS,
    "Demo_Quality": numbered(("Not sampled", "Niet bemonsterd"), ("Pending", "Wacht op uitslag"),
                             ("Released", "Vrijgegeven"), ("Rejected", "Afgekeurd")),
    "Demo_Clean": numbered(("Dirty", "Vuil"), ("Cleaning", "In reiniging"), ("Clean", "Schoon"), ("Expired", "Verlopen")),
    "Demo_Programs": numbered(("Full wash", "Volledige reiniging"), ("Water rinse", "Waterspoeling")),
    "Demo_DriveFault": numbered(("No fault", "Geen storing"), ("Overcurrent", "Overstroom"),
                                  ("Overheated", "Te warm"), ("Drive link lost", "Verbinding weg")),
    "Demo_Batch": {10: ("Fill", "Vullen"), 20: ("Store", "Bewaren"), 30: ("Empty", "Legen")},
}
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
        attr("IL", "BOOL", (16, 0), "Interlocked: cannot start", "Vergrendeld: kan niet starten", scan_group="fast", historize=True),
        attr("RF", "BOOL", (16, 1), "Running fault: goes to held", "Running fault: gaat naar held", scan_group="fast", historize=True,
             alarms=[alarm("RF", 300, "Running fault. Check phase before restart", "Bedrijfsstoring. Controleer fase voor herstart")]),
    ],
}  # fmt: skip


def phase_template(name, text, dutch, interlocks, running_faults):
    """A phase with its conditions, given as numbers from REASONS.

    A condition is a bit, true = blocks (`IL1`... from byte 20, `RF1`... from byte 24), and the number of its text
    (`IL1_Text`... from byte 32, `RF1_Text`... from byte 64). `sim_start` is what the simulated PLC sends as number.
    """
    conditions = condition_fields(name, interlocks, running_faults)
    return {"name": name, "level": "equipment_module", "parent": "Demo_Phase", "description": text,
            "description_i18n": nl(dutch), "attributes": conditions}  # fmt: skip


PHASES = {
    "Fill": phase_template("Demo_Phase_Fill", "Fill", "Vullen",
                           [101, 203, 202, 102, 107, 204, 108, 105, 311], [301, 104, 105, 401, 304, 310, 312, 311]),
    "Empt": phase_template("Demo_Phase_Empty", "Empty", "Legen",
                           [203, 201, 103, 106, 204, 402, 112, 311], [302, 303, 402, 403, 311]),
    "Agit": phase_template("Demo_Phase_Agit", "Agitate", "Roeren", [109, 105, 204], [305, 105, 109, 307]),
    "Cool": phase_template("Demo_Phase_Cool", "Cool", "Koelen", [103, 306, 404], [308, 309, 111]),
    "CIP": phase_template("Demo_Phase_CIP", "Clean", "Reinigen", [110, 205, 501, 502, 105], [503, 504, 505, 506, 507, 508]),
    "QC": phase_template("Demo_Phase_QC", "Quality check", "Kwaliteitscontrole",
                         [103, 201, 202, 203, 306, 601], [602, 603, 305]),
    "Maint": phase_template("Demo_Phase_Maint", "Maintenance", "Onderhoud", [110, 205], []),
}
PROCESS_PHASES = {}
for key, (en, dutch, il, rf, steps) in PROGRAMS.items():
    code = "Demo_Phase_" + key
    PROCESS_PHASES[key] = phase_template(code, en, dutch, il, rf)
    LISTS[code] = numbered(*steps)

# A service tank supplies a line. It needs no milk release or product flushing.
SERVICE = {
    "Fill": phase_template("Demo_Service_Fill", "Fill", "Vullen", [102, 202, 204, 105], [301, 104, 401, 310, 311]),
    "Empt": phase_template("Demo_Service_Empty", "Empty", "Legen", [103, 201, 204, 402], [302, 403, 311]),
    "CIP": phase_template("Demo_Line_CIP", "Clean", "Reinigen", [205, 501, 502, 311], [503, 504, 505, 506, 507, 508]),
}
LISTS["Demo_Service_Fill"] = numbered(("Check supply", "Aanvoer controleren"), ("Fill", "Vullen"), ("Close inlet", "Inlaat sluiten"))
LISTS["Demo_Service_Empty"] = numbered(("Open outlet", "Uitlaat openen"), ("Supply line", "Leiding voeden"), ("Close outlet", "Uitlaat sluiten"))
LISTS["Demo_Line_CIP"] = STEPS["Demo_Phase_CIP"]
LISTS["Demo_Owner"] = numbered(("Free", "Vrij"), *((p["description"], p["description_i18n"]["nl"]) for p in [*PHASES.values(), *PROCESS_PHASES.values()]))
TEXT_LISTS = [
    {"name": name, "texts": {str(no): {"en": en, "nl": dutch} for no, (en, dutch) in sorted(texts.items())}}
    for name, texts in LISTS.items()
]

# Tank DB. 0–99 process and batch, 100–249 settings, 250–299 sample, 300 onward phase slots.
BATCH = {"batch_id": "BatchID", "step": "StepNo", "work_id": "WorkID",
         "product": "Product", "recipe": "Recipe", "held": "AnyPhaseHeld"}


def aliases(key, phase, base):
    # The simulator handles a command once, on the tank. Include its two summary bits there too.
    for a, offset in zip(PHASE["attributes"][:3], (0, 2, 4)):
        name = a["name"]
        more = {"historize": True, "role": "state"}
        if name == "C":
            more = {"access": "read_write", "operate": a["operate"] | {"status": key + "_State"}}
        if name == "StepNo":
            more["text_list"] = phase["name"]
        yield attr(key + "_" + name, a["data_type"], base + offset,
                   phase["description"] + " · " + a["description"],
                   phase["description_i18n"]["nl"] + " · " + a["description_i18n"]["nl"], **more)
    for bit, kind, en, dutch in ((0, "IL", "Start blocked", "Start geblokkeerd"), (1, "RF", "Running fault", "Bedrijfsstoring")):
        yield attr(key + "_" + kind, "BOOL", (base + 16, bit), phase["description"] + " · " + en,
                   phase["description_i18n"]["nl"] + " · " + dutch, scan_group="fast", historize=True)


TANK_STATUS = [
    attr("Level", "REAL", 0, "Level", "Niveau", unit="%", historize=True, log_deadband=0.2, role="analog",
         alarms=[alarm("HIGH", 500, "Level high: {value} %", "Niveau hoog: {value} %", {"op": "above", "limit": 92})]),
    attr("Volume", "REAL", 4, "Volume", "Volume", unit="l", role="analog"),
    attr("Temp", "REAL", 8, "Temperature", "Temperatuur", unit="°C", historize=True, log_deadband=0.1, role="analog"),
    attr("ManwayOpen", "BOOL", (12, 0), "Manway open", "Mangat open", historize=True,
         alarms=[alarm("MANWAY", 300, "Manway open", "Mangat open")]),
    attr("AnyPhaseRunning", "BOOL", (12, 1), "A phase is running", "Er loopt een fase", historize=True),
    attr("AnyPhaseHeld", "BOOL", (12, 2), "A phase is held", "Er staat een fase in held", historize=True),
    attr("AlarmCount", "INT", 98, "Active alarms", "Actieve alarmen", historize=True),
    attr("Weight", "REAL", 16, "Weight", "Gewicht", unit="kg", role="analog"),
    attr("LowLevel", "BOOL", (13, 0), "Low level", "Laag niveau", historize=True),
    attr("HighLevel", "BOOL", (13, 1), "High level", "Hoog niveau", historize=True),
    attr("HighHighLevel", "BOOL", (13, 2), "High-high level", "Hoog-hoog niveau", historize=True,
         alarms=[alarm("HH", 100, "High-high level. Check inlet", "Hoog-hoog niveau. Controleer inlaat")]),
    attr("AgeWarningActive", "BOOL", (13, 3), "Product age warning", "Waarschuwing producttijd",
         alarms=[alarm("AGE", 600, "Product nearing age limit", "Producttijd bijna verstreken")]),
    attr("AgeLimitActive", "BOOL", (13, 4), "Product age exceeded", "Producttijd overschreden",
         alarms=[alarm("LIMIT", 300, "Product age exceeded", "Producttijd overschreden")]),
    attr("CleanStatus", "INT", 20, "Cleaning status", "Reinigingsstatus", text_list="Demo_Clean", historize=True),
    attr("Quality", "INT", 22, "Quality", "Kwaliteit", text_list="Demo_Quality", historize=True),
    attr("RemainTimeCleaned", "INT", 24, "Clean time left", "Schoontijd over", unit="h"),
    attr("ActualProductTime", "INT", 26, "Product age", "Producttijd", unit="min", historize=True),
    attr("BatchID", "D_INT", 28, "Batch", "Batch", role="identity", historize=True),
    attr("WorkID", "D_INT", 32, "Work order", "Werkorder", role="identity"),
    attr("StepNo", "INT", 36, "Batch step", "Batchstap", role="state", historize=True, text_list="Demo_Batch"),
    attr("Product", {"STRING": 20}, 38, "Product", "Product", role="identity"),
    attr("Recipe", {"STRING": 20}, 60, "Recipe", "Recept", role="identity"),
]

LAB = [
    attr("Sample" + key, "REAL", 250 + i * 4, en, dutch, unit=unit, historize=True, access="read_write",
         operate={"function": "value.write", "entry": {"min": lo, "max": hi}})
    for i, (key, en, dutch, unit, lo, hi, *_) in enumerate(SAMPLES)
]
SERVICE_TANKS = ("Balance", "Solution", "Water")
PHASE_ORDER = ("Fill", "Agit", "Cool", "QC", "Empt", "CIP", "Maint")
BATCH_KEYS = ("AlarmCount", "BatchID", "WorkID", "StepNo", "Product", "Recipe", "AnyPhaseHeld", "AnyPhaseRunning")
UNIT_PHASES = {"Tank": PHASES}
UNIT_SETTINGS = {"Tank": SETTINGS}
for group, keys in GROUPS.items():
    UNIT_PHASES[group] = {k: (PROCESS_PHASES.get(k) or SERVICE.get(k) or PHASES[k]) for k in keys}
    UNIT_SETTINGS[group] = {k: SETPOINTS.get(k, SETTINGS.get(k, [])) for k in keys}
    if group in SERVICE_TANKS:
        UNIT_SETTINGS[group]["Storage"] = SETTINGS["Storage"]
    # Service tanks have no product rinse sequence, lines have no tank agitator.
    for k, keep in {"Fill": ["Fill_MaxLevel"], "Empt": ["Empt_EmptyDelay"],
                    "CIP": ["CIP_Program", "CIP_ReturnSpeed", "CIP_DripTime"]}.items():
        if k in keys:
            UNIT_SETTINGS[group][k] = [s for s in SETTINGS[k] if s.name in keep]

AREA = {"name": "Demo_Area", "level": "area", "parameters": ["db", "base"], "attributes": [
    attr("HighestAlarm", "INT", 0, "Highest alarm priority", "Hoogste prioriteit", historize=True),
    {"name": "AnyPhaseRunning", "data_type": "BOOL", "description": "Phase running",
     "description_i18n": nl("Fase loopt"), "historize": True},
    {"name": "AnyPhaseHeld", "data_type": "BOOL", "description": "Phase held",
     "description_i18n": nl("Fase gepauzeerd"), "historize": True},
    attr("AlarmCount", "INT", 4, "Active alarms", "Actieve alarmen", historize=True)],
    "description": "Part of the demo plant", "description_i18n": nl("Deel van de demofabriek")}
DEVICES = [{"name": f"PLC{n}", "kind": "s7", "address": f"127.0.0.1:{10102+n}", "rack": 0, "slot": 2,
            "scan_groups": {"default": 1000, "fast": 500}} for n in (1, 2)]
INSTANCES = []


def add(name, template, parent, device, db, base, en, dutch, overrides):
    obj = {"name": name, "template": template, "device": device, "description": en, "description_i18n": nl(dutch),
           "overrides": overrides, "parameters": {"db": str(db), "base": str(base)}}
    if parent:
        obj["parent"] = parent
    INSTANCES.append(obj)


for area, (section, en, dutch) in AREAS.items():
    units = [name for name, parent, *_ in UNITS + TANKS if parent == area]
    data = starts([], HighestAlarm=0, AlarmCount=0)
    for field in ("AnyPhaseRunning", "AnyPhaseHeld"):
        formula = " or ".join(f"{name}.{field}" for name in units)
        data[field] = {"calc": {"formula": formula, "every_s": 1}}
    add(area, "Demo_Area", None, plc(section), 90, section * 8, en, dutch, data)


def settings(group):
    return [s for items in UNIT_SETTINGS[group].values() for s in items]


def slots(group):
    for i, (key, phase) in enumerate(UNIT_PHASES[group].items()):
        yield key, phase, 300 + i * PHASE_SIZE


def unit_template(group, en, dutch):
    if group == "Tank":
        data = TANK_STATUS + LAB
    elif group in SERVICE_TANKS:
        data = [a for a in TANK_STATUS if a["name"] != "Quality"]
    else:
        data = [a for a in TANK_STATUS if a["name"] in BATCH_KEYS] + READINGS[group]
    return {"name": "Demo_" + group, "level": "unit", "parameters": ["db", "base"], "batch": BATCH,
            "description": en, "description_i18n": nl(dutch),
            "attributes": [*data, *(a for slot in slots(group) for a in aliases(*slot)),
                           *(s.attribute() for s in settings(group))]}


def unit(name, area, group, db, en, dutch, values, steps=None):
    device = plc(AREAS[area][0])
    index = db % 10
    init = dict(AlarmCount=0, Product="RM", WorkID=db * 10, BatchID=db * 100 + 1, StepNo=20)
    if group == "Tank" and area == "Intake":
        init.update(BatchID=100800 + db - 100, WorkID=10080)
    if "Level" in values:
        level = values["Level"]
        init.update(Volume=level * 500, Weight=level * 500, LowLevel=str(level <= 1).lower(),
                    CleanStatus=3, RemainTimeCleaned=8, ActualProductTime=60 * index)
    if group == "Tank":
        init.update(SampleFat=3.5 if area == "Storage" else 4.05, SampleProtein=3.45,
                    SamplePH=6.72, SampleTemp=values["Temp"])
    init.update(values)
    if group == "Utilities":
        init.update(Product="UT", WorkID=0, BatchID=0, StepNo=0)
    init["Recipe"] = init["Product"] + "01"
    overrides = starts(settings(group), **init)
    add(name, "Demo_" + group, area, device, db, 0, en, dutch, overrides)
    # Initial snapshot. Use the same reason codes as the phase lists.
    blocked = set()
    if "Level" in values:
        blocked.add(110 if level > 1 else 103)
    if group == "Tank":
        if level < float(overrides["Agit_LowLevel"]["sim_start"]):
            blocked.add(109)
        blocked.add(601 if values["Quality"] == 3 else 106)
    for key, phase, base in slots(group):
        active = {a["name"][:-5]: "true" for a in phase["attributes"] if a["name"].startswith("IL")
                  and a["name"].endswith("_Text") and int(a["sim_start"]) in blocked}
        initial = starts([], State=512, IL=str(bool(active)).lower(), **active)
        overrides[key + "_State"] = initial["State"]
        overrides[key + "_IL"] = initial["IL"]
        if steps and key in steps:
            initial["StepNo"] = overrides[key + "_StepNo"] = {"text_list": steps[key]}
        add(name + "_" + key, phase["name"], name, device, db, base,
            phase["description"], phase["description_i18n"]["nl"], initial)


UNIT_TYPES = {"Tank": ("Product tank", "Producttank"), "Bay": ("Unloading bay", "Losplaats"),
              "Solution": ("Cleaning solution tank", "Tank voor reinigingsmiddel")}
for name, area, group, db, en, dutch, values in UNITS:
    UNIT_TYPES.setdefault(group, (en, dutch))
    unit(name, area, group, db, en, dutch, values)
for name, area, db, en, dutch, product, level, temp, quality, steps, values in TANKS:
    unit(name, area, "Tank", db, en, dutch, dict(Product=product, Level=level, Temp=temp, Quality=quality, **values), steps)

OBJECTS = {obj["name"]: obj for obj in INSTANCES}
INSTANCES.extend(equipment(OBJECTS))
INSTANCES.extend(transfers(OBJECTS))
for obj in OBJECTS.values():
    unit_name, _, phase_name = obj["name"].partition("_")
    if matrix := activation(obj["name"], unit_name, phase_name, [t[0] for t in TANKS]):
        obj["activation"] = matrix
TEMPLATES = [AREA, PHASE, *PHASES.values(), *SERVICE.values(), *PROCESS_PHASES.values(),
             *(unit_template(group, *texts) for group, texts in UNIT_TYPES.items()), *MODULES, TRANSFER]


def write(name, value):
    (HERE / name).write_text(json.dumps(value, indent=1, ensure_ascii=False) + "\n", encoding="utf-8")


if __name__ == "__main__":
    write("demo-plant.json", {"templates": TEMPLATES, "instances": INSTANCES, "devices": DEVICES})
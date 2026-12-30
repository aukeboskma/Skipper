"""Generate demo-plant.json. Each tank has a DB, each control module a slot in a section DB."""

import json
from pathlib import Path

from common import CONDITIONS, alarm, attr, nl, starts
from devices import MODULES, equipment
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
    401: ("Source not available", "Bron niet beschikbaar"),
    402: ("Destination not available", "Bestemming niet beschikbaar"),
    403: ("No flow", "Geen debiet"),
    404: ("No ice water", "Geen ijswater"),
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
    conditions = []
    for kind, bit_at, text_at, numbers, en, nl_text in (
        ("IL", 20, 32, interlocks, "Interlock", "Vergrendeling"),
        ("RF", 24, 64, running_faults, "Running fault", "Bedrijfsstoring"),
    ):
        assert len(numbers) <= 16, f"{name}: there is room for 16"
        for n, number in enumerate(numbers):
            conditions += [
                attr(f"{kind}{n + 1}", "BOOL", (bit_at + n // 8, n % 8), f"{en} {n + 1}", f"{nl_text} {n + 1}", scan_group="fast", historize=True),
                attr(f"{kind}{n + 1}_Text", "INT", text_at + 2 * n, f"Text of {en.lower()} {n + 1}", f"Tekst van {nl_text.lower()} {n + 1}",
                     text_list=CONDITIONS, historize=True, sim_start=str(number)),
            ]  # fmt: skip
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
PHASES_AT = {key: 300 + i * PHASE_SIZE for i, key in enumerate(PHASES)}
LISTS["Demo_Owner"] = numbered(("Free", "Vrij"), *((p["description"], p["description_i18n"]["nl"]) for p in PHASES.values()))
TEXT_LISTS = [
    {"name": name, "texts": {str(no): {"en": en, "nl": dutch} for no, (en, dutch) in sorted(texts.items())}}
    for name, texts in LISTS.items()
]

# Tank DB. 0–99 process and batch, 100–249 settings, 250–299 sample, 300 onward phase slots.
BATCH = {"batch_id": "BatchID", "step": "StepNo", "work_id": "WorkID",
         "product": "Product", "recipe": "Recipe", "held": "AnyPhaseHeld"}


def aliases(key):
    base = PHASES_AT[key]
    phase = PHASES[key]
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
    attr("AnyPhaseRunning", "BOOL", (12, 1), "A phase is running", "Er loopt een fase"),
    attr("AnyPhaseHeld", "BOOL", (12, 2), "A phase is held", "Er staat een fase in held", historize=True),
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
BASIC = ("Fill", "Empt")


def tank_settings(keys):
    return [s for group in (*keys, "Storage") for s in SETTINGS.get(group, [])]


def tank_template(name, keys, extra):
    return {"name": name, "level": "unit", "parameters": ["db", "base"], "batch": BATCH,
            "description": "Raw milk tank", "description_i18n": nl("Rauwemelktank"),
            "attributes": [*TANK_STATUS, *extra, *(a for key in keys for a in aliases(key)),
                           *(s.attribute() for s in tank_settings(keys))]}


TANK = tank_template("Demo_Tank", PHASES, LAB)
BUFFER = tank_template("Demo_Buffer", BASIC, [])
AREA = {"name": "Demo_Area", "level": "area", "parameters": [], "attributes": [],
        "description": "Part of the demo plant", "description_i18n": nl("Deel van de demofabriek")}  # fmt: skip
DEVICES = [{"name": "PLC1", "kind": "s7", "address": "127.0.0.1:10103", "rack": 0, "slot": 2, "scan_groups": {"default": 1000, "fast": 500}}]
INSTANCES = [{"name": "Intake", "template": "Demo_Area", "description": "Raw milk intake", "description_i18n": nl("Ontvangst rauwe melk")}]


def tank(number, level, temp, quality, steps=None, **settings):
    """Retain the two-phase example for the other bays, including its alternate program."""
    name = f"TA100{number}00"
    keys = PHASES if number == 1 else BASIC
    steps = steps or {}

    def add(obj, template, parent, base, en, dutch, overrides):
        INSTANCES.append({"name": obj, "template": template, "parent": parent, "device": "PLC1",
                          "description": en, "description_i18n": nl(dutch), "overrides": overrides,
                          "parameters": {"db": str(100 + number), "base": str(base)}})

    values = starts(tank_settings(keys), Level=level, Temp=temp, Quality=quality, CleanStatus=3,
                    RemainTimeCleaned=8, ActualProductTime=60 * number, BatchID=100800 + number,
                    WorkID=10080, StepNo=20, Product="RM", Recipe="RM01", **settings)
    for key, own in steps.items():
        values[key + "_StepNo"] = {"text_list": own}
    add(name, TANK["name"] if number == 1 else BUFFER["name"], "Intake", 0,
        f"Raw milk tank {number}", f"Rauwemelktank {number}", values)

    for key in keys:
        template = PHASES[key]
        overrides = {"StepNo": {"text_list": steps[key]}} if key in steps else {}
        # Initial snapshot only. The demo PLC will evaluate these on every scan in round 4.
        if key == "Empt" and quality != 3:
            overrides.update(starts([], IL="true", IL4="true"))
        if key in ("CIP", "Maint"):
            overrides.update(starts([], IL="true", IL1="true"))
        add(name + "_" + key, template["name"], name, PHASES_AT[key],
            template["description"], template["description_i18n"]["nl"], overrides)


tank(1, 35, 5.2, 2, SampleFat=4.05, SampleProtein=3.45, SamplePH=6.72, SampleTemp=6.4)
tank(2, 60, 4.8, 3, steps={"Fill": "Demo_Fill_Slow"}, Fill_MaxLevel=85, Fill_DrainTime=20,
     Empt_EmptyDelay=30, Empt_FlushAmount=200)
tank(3, 18, 4.5, 1)
INSTANCES.extend(equipment({obj["name"]: obj for obj in INSTANCES if obj["template"] in ("Demo_Tank", "Demo_Buffer")}))

def write(name, value):
    (HERE / name).write_text(json.dumps(value, indent=1, ensure_ascii=False) + "\n", encoding="utf-8")


if __name__ == "__main__":
    write("demo-plant.json", {"templates": [AREA, PHASE, *PHASES.values(), TANK, BUFFER, *MODULES], "instances": INSTANCES, "devices": DEVICES})

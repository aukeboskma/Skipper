"""The route matrix. Object names and commands follow docs/plc-units.md."""

from common import Setting, alarm, attr, condition_fields, nl, starts

RAW = ("TA100100", "TA100200", "TA100300")
STORE = ("TA200100", "TA200200", "TA200300")
# (source, destination, initial target in litres). Preserve the order for DB offsets.
ROUTES = [
    *((bay, tank, 20000) for bay in ("PL100001", "PL100002") for tank in RAW),
    *((tank, "WW150100", 50000) for tank in RAW),
    *(("WW150100", tank, 40000) for tank in STORE),
    ("SE160100", "TA160200", 40000),
    *((tank, "DL200100", 50000) for tank in STORE),
]
TARGET = Setting("Doel", 28, "Target", "Doel", "l", 5000, 1, 50000)
INTERLOCKS = [401, 402, 412, 311]
FAULTS = [409, 410, 403, 330, 329, 311]


def status_bit(name, code, en, dutch):
    # The simulator writes the status word. Do not assign overlapping DBX addresses.
    return {"name": name, "description": en, "description_i18n": nl(dutch), "data_type": "BOOL",
            "calc": {"formula": f"Status == {code}", "every_s": 1}, "historize": True}


TRANSFER = {
    "name": "Demo_Transfer", "level": "equipment_module", "parameters": ["db", "base"],
    "description": "Product transfer", "description_i18n": nl("Productroute"), "attributes": [
        attr("Status", "INT", 0, "State", "Toestand", role="state", historize=True, sim_start="512"),
        attr("Gevraagd", "BOOL", (2, 0), "Requested", "Gevraagd", historize=True),
        attr("Geselecteerd", "BOOL", (2, 1), "Selected", "Geselecteerd", historize=True),
        status_bit("Actief", 1152, "Running", "Loopt"), status_bit("Held", 4224, "Held", "Gepauzeerd"),
        attr("Storing", "BOOL", (2, 2), "Fault", "Storing", historize=True,
             alarms=[alarm("FAULT", 300, "Route fault", "Routestoring")]),
        attr("Commando", "D_INT", 4, "Command", "Commando", access="read_write", scan_group="fast",
             operate={"function": "xfer.command", "confirm": "confirm", "status": "Status"}),
        attr("Volgorde", "INT", 8, "Queue position", "Plaats in rij", historize=True),
        attr("Acquired", "D_INT", 10, "Acquired", "In gebruik"),
        attr("Interlock", "BOOL", (16, 0), "Interlock", "Blokkering", historize=True),
        attr("RF", "BOOL", (16, 1), "Running fault", "Bedrijfsstoring", historize=True,
             alarms=[alarm("RF", 300, "Route held", "Route gepauzeerd door storing")]),
        TARGET.attribute(), *condition_fields("Demo_Transfer", INTERLOCKS, FAULTS),
        attr("Hoeveelheid", "REAL", 96, "Transferred", "Verplaatst", unit="l", historize=True, role="counter"),
        attr("Gealloceerd", "D_INT", 100, "Batch", "Batch"),
        attr("Source", {"STRING": 10}, 104, "Source", "Bron"),
        attr("Destination", {"STRING": 10}, 116, "Destination", "Bestemming"),
    ]}


def transfers(objects):
    for i, (src, dst, target) in enumerate(ROUTES):
        parent = src if src.startswith("TA") else dst
        a, b = objects[src], objects[dst]
        # Product release applies only when emptying a vessel.
        release = a["overrides"].get("Quality", {}).get("sim_start")
        initial = starts([TARGET], Doel=target, Source=src, Destination=dst, Hoeveelheid=0, Volgorde=0,
                         Gevraagd="false", Geselecteerd="false")
        if release:
            initial["IL1_Text"] = {"sim_start": "106"}
            if release != "3":
                initial.update(starts([], Interlock="true", IL1="true"))
        if dst.startswith("TA"):
            initial["IL2_Text"] = {"sim_start": "411"}
        yield {"name": f"{src}_{dst}_Xfer", "template": "Demo_Transfer", "parent": parent,
               "device": a["device"], "parameters": {"db": "300", "base": str(i * 160)},
               "description": f"{a['description']} → {b['description']}",
               "description_i18n": nl(f"{a['description_i18n']['nl']} → {b['description_i18n']['nl']}"),
               "overrides": initial}

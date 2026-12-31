"""Unit, phase, area and route faceplates."""

from controls import alarms, button, buttons, case, heading, parameter, settings_tab, state, tab, trend, val
from device_plates import module_plate
from devices import MODULES
from model import PHASE_ORDER, SERVICE_TANKS, UNIT_PHASES, UNIT_SETTINGS
from settings import SAMPLES
from transfers import FAULTS, INTERLOCKS, TARGET
from units import READINGS


def sample():
    rows = [heading("Check the batch above. Click a result to enter it after mixing.",
                    "Controleer de batch hierboven. Klik na het roeren op een uitslag om die in te voeren."),
            val("QC_MixTime", "Mix time", "Roertijd"), val("QC_WaitTime", "Timeout", "Wachttijd"),
            state("Agit", "Roeren", case("Agit_State == 1152", "Running", "Loopt", "@active"),
                  case("Agit_State == 4224", "Held", "Gepauzeerd", "@paused"),
                  case("Agit_State != 1152 and Agit_State != 4224", "Off", "Uit"))]
    for key, en, dutch, unit, lo, hi, low, high, dec in SAMPLES:
        a, b, result = "QC_" + key + "Min", "QC_" + key + "Max", "Sample" + key
        rows.extend([
            heading(en, dutch),
            val(result, "Result", "Uitslag", dec, big=True), val(a, "Min.", "Min.", dec), val(b, "Max.", "Max.", dec),
            state("Check", "Beoordeling", case("Quality == 1", "Not sampled", "Geen monster"),
                  case(f"{a} > {b}", "Check limits", "Controleer grenzen", "@bad"),
                  case(f"{result} < {a}", "Too low", "Te laag", "@bad"),
                  case(f"{result} > {b}", "Too high", "Te hoog", "@bad"),
                  case(f"{result} >= {a} and {result} <= {b}", "In range", "Goed", "@active")),
        ])
    return tab("Sample", "Monster", *rows)


def activity():
    return state("Activity", "Bedrijf", case("AnyPhaseHeld", "Held", "Gepauzeerd", "@paused"),
                 case("AnyPhaseRunning", "Running", "Loopt", "@active"),
                 case("not AnyPhaseRunning and not AnyPhaseHeld", "Idle", "Rust"))


def grouped_settings(group):
    rows = []
    offset = 0
    for key, items in UNIT_SETTINGS[group].items():
        if not items:
            continue
        p = UNIT_PHASES[group].get(key)
        title = heading(p["description"], p["description_i18n"]["nl"]) if p else heading("Storage", "Bewaren")
        rows.append(title | {"id": f"parameters_{len(rows)+1+offset}"})
        if group == "Tank" and key == "CIP":
            offset = 2  # retain IDs after the retired program legend and readback
        for item in items:
            control = parameter(item)
            control.setdefault("id", f"parameters_{len(rows)+1+offset}")
            rows.append(control)
    return settings_tab(rows)


def unit_plate(group):
    phases = UNIT_PHASES[group]
    keys = list(PHASE_ORDER if group == "Tank" else phases)
    tank = group == "Tank" or group in SERVICE_TANKS
    blocks = [state("Sample" if k == "QC" else p["description"], "Monster" if k == "QC" else p["description_i18n"]["nl"],
                    case(k + "_RF", "Running fault", "Bedrijfsstoring", "@fault"),
                    case(k + "_IL", "Blocked", "Geblokkeerd"),
                    case(f"not {k}_IL and not {k}_RF", "Clear", "Vrij"))
              for k, p in phases.items()]
    header = [activity(), val("BatchID", "Batch", "Batch")]
    if group == "Utilities":
        header = [activity(), val("Trip", "Trip", "Uitval")]
    elif group == "Tank":
        header.append(val("Quality", "Quality", "Kwaliteit"))
    else:
        header.append(val("Product", "Product", "Product"))
    if tank:
        readings = [val("Level", "Level", "Niveau", 1, big=True), val("Volume", "Volume", "Volume"),
                    val("Temp", "Temperature", "Temperatuur", 1), val("Weight", "Weight", "Gewicht"),
                    val("Product", "Product", "Product"), val("StepNo", "Batch step", "Batchstap")]
        pens = ["Level", "Temp"] + (["Quality"] if group == "Tank" else []) + ["Empt_StepNo"]
    else:
        readings = [val(a["name"], a["description"], a["description_i18n"]["nl"], 1 if a.get("unit") else 0,
                        big=i == 0) for i, a in enumerate(READINGS[group])]
        pens = [a["name"] for a in READINGS[group] if a.get("unit")][:3]
    overview = [*readings, heading("Start permissions · see Phases for reasons", "Startvoorwaarden · zie Fasen voor de oorzaken"),
                *blocks]
    if tank:
        overview.extend([
            heading("Tank", "Tank"),
            val("CleanStatus", "Cleaning", "Reiniging"), val("RemainTimeCleaned", "Clean time left", "Schoontijd over"),
            val("ManwayOpen", "Manway open", "Mangat open"),
            val("ActualProductTime", "Product age", "Producttijd"), val("AgeWarning", "Warning", "Waarschuwing"),
            val("AgeLimit", "Limit", "Grens"), val("LowLevel", "Low", "Laag"), val("HighLevel", "High", "Hoog"),
            val("HighHighLevel", "High-high", "Hoog-hoog")])
    board = {"type": "unitboard", "phaseTemplate": "Demo_Phase", "phases": keys}
    sections = [tab("Overview", "Overzicht", *overview), tab("Phases", "Fasen", board)]
    if group == "Tank":
        sections.append(sample())
    sections.append(grouped_settings(group))
    if group in ("Bay", "Dispatch", "Tank", "Pasteuriser", "Separator"):
        routes = dict(board)
        if group not in ("Bay", "Separator"):
            routes["sources"] = "*_{object}_Xfer"
        if group != "Dispatch":
            routes["destinations"] = "{object}_*_Xfer"
        sections.append(tab("Routes", "Routes", routes))
    step = {"Pasteuriser": "Prod", "Separator": "Separate", "Station": "Circuit1"}.get(group, keys[0])
    sections.extend([alarms(True), trend(pens, step=step + "_StepNo"), tab("Notes", "Notities", {"type": "notes"})])
    return {"title": "{object}", "appliesTo": ["Demo_" + group], "tabs": True, "width": 960,
            "header": tab("Header", "Kop", *header)["controls"], "sections": sections}


def transfer_plate():
    free = "Status == 512 and not Interlock and not RF and not Storing"
    active = "Status == 1152 or Status == 4224"

    def send(code, en, dutch, when):
        return button("Commando", code, en, dutch, when) | {"confirm": True}

    mode = state("Route", "Route",
                 case("Storing", "Fault", "Storing", "@fault"),
                 case("Status == 4224", "Held", "Gepauzeerd", "@paused"),
                 case("Status == 1152", "Running", "Loopt", "@active"),
                 case("Status == 8192", "Aborted", "Afgebroken"),
                 case("Status == 16384", "Stopped", "Gestopt"),
                 case("Status == 2048", "Complete", "Gereed"),
                 case("Geselecteerd", "Selected", "Geselecteerd", "@requested"),
                 case("Gevraagd", "Requested", "Gevraagd"),
                 case("Status == 512", "Idle", "Rust"))
    conditions = []
    for prefix, rows, en, dutch in (("IL", INTERLOCKS, "Start", "Start"), ("RF", FAULTS, "Running", "Tijdens bedrijf")):
        conditions.append(heading(en, dutch))
        for i in range(1, len(rows) + 1):
            k = f"{prefix}{i}"
            conditions.extend([state(k, k, case(k, "Blocked", "Blokkeert", "@paused" if prefix == "IL" else "@fault"),
                                     case("not " + k, "Clear", "Vrij")),
                               val(k + "_Text", "Condition", "Voorwaarde"), heading("", "")])
    return {"title": "{object}", "appliesTo": ["Demo_Transfer"], "tabs": True, "width": 960, "sections": [
        tab("Control", "Bediening", mode, val("Source", "Source", "Bron"), val("Destination", "Destination", "Bestemming"),
            buttons("Request", "Aanvraag",
                    send(1073741824, "Request", "Aanvragen", free + " and not Gevraagd and not Geselecteerd"),
                    send(1073741824, "Release", "Vrijgeven", "Status == 512 and (Gevraagd or Geselecteerd)")),
            buttons("Transfer", "Transport", send(65536, "Start", "Start", free + " and Geselecteerd"),
                    send(262144, "Hold", "Pauze", "Status == 1152"),
                    send(524288, "Restart", "Herstart", "Status == 4224 and not RF"),
                    send(2097152, "Finalize", "Afronden", "(" + active + ") and not RF"),
                    send(4194304, "Stop", "Stop", active), send(1048576, "Abort", "Afbreken", active),
                    send(131072, "Reset", "Reset", "Status == 2048 or Status == 8192 or Status == 16384")),
            heading("Availability · see Conditions", "Beschikbaarheid · zie Voorwaarden"),
            val("Volgorde", "Queue position", "Plaats in rij"), val("Interlock", "Interlock", "Blokkering"),
            val("RF", "Running fault", "Storing actief"),
            heading("Signals", "Signalen"), val("Gevraagd", "Requested", "Gevraagd"),
            val("Geselecteerd", "Selected", "Geselecteerd"),
            state("Running", "Loopt", case("Status == 1152", "Yes", "Ja", "@active"),
                  case("Status != 1152", "No", "Nee")),
            val("Doel", "Target", "Doel"), val("Hoeveelheid", "Transferred", "Verplaatst"), val("Gealloceerd", "Batch", "Batch")),
        tab("Conditions", "Voorwaarden", *conditions), settings_tab([TARGET]), alarms(),
        trend(["Hoeveelheid", "Doel", "Status"])]}


PLATES = {
    "Demo tank" if group == "Tank" else "Demo " + group: unit_plate(group) for group in UNIT_PHASES
}
PLATES.update({m["name"].replace("_", " "): module_plate(m) for m in MODULES if m["name"] != "Demo_Device"})
PLATES["Demo Transfer"] = transfer_plate()
PLATES["Demo Area"] = {"title": "{object}", "appliesTo": ["Demo_Area"], "tabs": True, "width": 960, "sections": [
    tab("Overview", "Overzicht", activity(), val("AlarmCount", "Alarms", "Alarmen"),
        state("Priority", "Prioriteit", case("HighestAlarm == 0", "None", "Geen"),
              case("HighestAlarm > 0", "See alarms", "Zie alarmen")),
        heading("Signals", "Signalen"), val("HighestAlarm", "Top priority", "Hoogste prio"),
        val("AnyPhaseRunning", "Running", "Loopt"), val("AnyPhaseHeld", "Held", "Gepauzeerd")),
    alarms(True), trend(["AlarmCount", "HighestAlarm"])]}
PLATES["Demo Phase"] = {"title": "{object}", "appliesTo": ["Demo_Phase"], "tabs": True, "width": 960, "sections": [
    tab("Control", "Bediening", {"type": "unitboard", "phaseTemplate": "Demo_Phase"}),
    alarms(), trend(["State", "IL", "RF"], step="StepNo")]}

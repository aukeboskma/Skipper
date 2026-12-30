"""Faceplates use the same labels, units and limits as the model."""

from common import nl
from devices import MODULES, PARAMS
from model import BASIC, PHASES
from settings import SAMPLES, SETTINGS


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
                  case(f"{a} > {b}", "Check limits", "Controleer grenzen"),
                  case(f"{result} < {a}", "Too low", "Te laag"), case(f"{result} > {b}", "Too high", "Te hoog"),
                  case(f"{result} >= {a} and {result} <= {b}", "In range", "Goed", "@active")),
        ])
    return tab("Sample", "Monster", *rows)


def tank_faceplate(full):
    keys = list(PHASES if full else BASIC)
    parameters = []
    for key in [*keys, "Storage"]:
        if key not in SETTINGS:
            continue
        p = PHASES.get(key)
        parameters.append(heading(p["description"], p["description_i18n"]["nl"]) if p else heading("Storage", "Bewaren"))
        if key == "CIP":
            parameters.extend([heading("0 off · 1 full wash · 2 water rinse", "0 uit · 1 volledige reiniging · 2 waterspoeling"),
                               val("CIP_Program", "Selected", "Gekozen")])
        parameters.extend(setting(s) for s in SETTINGS[key])
    status = state("Activity", "Bedrijf", case("AnyPhaseHeld", "Held", "Gepauzeerd", "@paused"),
                   case("AnyPhaseRunning", "Running", "Loopt", "@active"),
                   case("not AnyPhaseRunning and not AnyPhaseHeld", "Idle", "Rust"))
    blocks = [state("Sample" if key == "QC" else p["description"], "Monster" if key == "QC" else p["description_i18n"]["nl"],
                    case(key + "_RF", "Running fault", "Bedrijfsstoring", "@fault"),
                    case(key + "_IL", "Blocked", "Geblokkeerd"),
                    case(f"not {key}_IL and not {key}_RF", "Clear", "Vrij"))
              for key, p in PHASES.items() if key in keys]
    return {"title": "{object}", "appliesTo": ["Demo_Tank" if full else "Demo_Buffer"], "tabs": True, "width": 960,
            "header": tab("Header", "Kop", status, val("BatchID", "Batch", "Batch"),
                          val("Quality", "Quality", "Kwaliteit"))["controls"],
            "sections": [
                tab("Overview", "Overzicht",
                    val("Level", "Level", "Niveau", 1, big=True), val("Volume", "Volume", "Volume"),
                    val("Temp", "Temperature", "Temperatuur", 1), val("Weight", "Weight", "Gewicht"),
                    val("Product", "Product", "Product"), val("StepNo", "Batch step", "Batchstap"),
                    heading("Start permissions · see Phases for reasons", "Startvoorwaarden · zie Fasen voor de oorzaken"),
                    *blocks,
                    heading("Tank", "Tank"),
                    val("CleanStatus", "Cleaning", "Reiniging"), val("RemainTimeCleaned", "Clean time left", "Schoontijd over"),
                    val("ManwayOpen", "Manway open", "Mangat open"),
                    val("ActualProductTime", "Product age", "Producttijd"), val("AgeWarning", "Warning", "Waarschuwing"),
                    val("AgeLimit", "Limit", "Grens"), val("LowLevel", "Low", "Laag"), val("HighLevel", "High", "Hoog"),
                    val("HighHighLevel", "High-high", "Hoog-hoog")),
                tab("Phases", "Fasen", {"type": "unitboard", "phaseTemplate": "Demo_Phase"}),
                *([sample()] if full else []),
                tab("Parameters", "Parameters", *parameters), alarms(True),
                trend(["Level", "Temp", "Quality", *[k + "_StepNo" for k in keys if k != "Fill"]], step="Fill_StepNo"),
                tab("Notes", "Notities", {"type": "notes"}),
            ]}


def button(name, value, en, dutch, expr):
    return caption(en, dutch, attr=name, value=value, enabledWhen=[{"expr": expr}])


def buttons(en, dutch, *items):
    return label(en, dutch, type="buttons", buttons=list(items))


def manual(name, en, dutch, on, off, extra=""):
    allowed = "Hand and not Alloc" + extra
    return buttons(en, dutch, button(name, True, *on, allowed + " and not IL and not Storing"),
                   button(name, False, *off, allowed))


def module_plate(key):
    templates = {m["name"]: m for m in MODULES}
    base = key if key in PARAMS else templates[key]["parent"]
    attrs = {a["name"]: a for m in MODULES if m["name"] in ("Demo_Device", base, key) for a in m["attributes"]}

    def read(name):
        a = attrs[name]
        return val(name, a["description"], a["description_i18n"]["nl"], 1 if a["data_type"] == "REAL" else 0)

    if base == "Demo_Valve":
        signals = ["Main1Auto", "Open", "IsOpen", "IsDicht"]
        detail = ["Main_Fault", "OpenFault", "CloseFault", "LossFault", "Cycles", "FaultCount"]
        main = [state("Position", "Stand", case("IsOpen and IsDicht", "Conflicting limits", "Beide eindstanden", "@fault"),
                      case("IsOpen", "Open", "Open", "@active"), case("IsDicht", "Closed", "Dicht"),
                      case("not IsOpen and not IsDicht", "In transit", "Tussenstand"))]
        controls = [manual("ManMain1", "Valve", "Klep", ("Open", "Open"), ("Close", "Sluiten"))]
    elif base == "Demo_Motor":
        signals = ["RunAuto", "Draait", "Fwd_FB"]
        detail = ["Fwd_Fault", "ThermalFault", "IsolatorOff", "Hours", "Starts"]
        main = []
        controls = [manual("ManRun", "Motor", "Motor", ("Start", "Start"), ("Stop", "Stop"))]
        if key == "Demo_Agitator":
            signals.extend(["Low", "LowSpeed_FB", "HighSpeed_FB", "Toerental"])
            controls.append(manual("ManLow", "Speed", "Toerental", ("Low", "Laag"), ("High", "Hoog"),
                                   " and Draait and not IL and not Storing"))
    elif base == "Demo_Measurement":
        signals = ["PV"] + (["Totaal"] if key == "Demo_Flow" else [])
        detail = ["Raw", "OutOfRange", "WireBreak"]
        main = []
        controls = [label("Manual value", "Handwaarde", type="setpoint", attr="ManualValue", decimals=1,
                          min=0 if key == "Demo_Flow" else -50, max=200,
                          enabledWhen=[{"expr": "Hand and not Alloc and not IL"}])]
    else:
        signals, detail = ["Input", "Signaal"], ["Edges"]
        main = [read("ManualValue")]
        controls = [manual("ManualValue", "Manual value", "Handwaarde", ("On", "Aan"), ("Off", "Uit"))]
    return {"title": "{object}", "appliesTo": [key], "width": 560, "tabs": True, "sections": [
        tab("Control", "Bediening", *main, *map(read, signals),
            state("Mode", "Bedrijf", case("Hand", "Manual", "Hand", "@manual"), case("not Hand", "Automatic", "Automaat")),
            read("Alloc"), val("Owner", "Phase", "Fase"), read("IL"), read("Reason"), read("Storing"),
            buttons("Mode", "Bedrijf", button("ManMode", True, "Manual", "Hand", "not Hand and not Alloc and not IL"),
                    button("ManMode", True, "Automatic", "Automaat", "Hand")),
            *controls,
            buttons("Fault", "Storing", button("AlarmReset", True, "Reset", "Reset", "Storing or UnAck_Fault"))),
        tab("Diagnostics", "Diagnose", read("UnAck_Fault"), read("HW_Fault"), *map(read, detail),
            read("Simulatie"), read("Onderdrukt"),
            buttons("Feedback", "Terugmelding", button("SimMode", True, "Simulate", "Simuleren", "not Simulatie and not Alloc"),
                    button("SimMode", True, "Field", "Veld", "Simulatie")),
            buttons("Alarms", "Alarmen", button("AlarmSupressMode", True, "Suppress", "Onderdrukken", "not Onderdrukt"),
                    button("AlarmSupressMode", True, "Restore", "Herstellen", "Onderdrukt"))),
        tab("Parameters", "Parameters", *map(setting, PARAMS[base])), alarms(), trend(signals),
    ]}


PLATES = {"Demo tank": tank_faceplate(True), "Demo buffer": tank_faceplate(False),
          **{m["name"].replace("_", " "): module_plate(m["name"]) for m in MODULES if m["name"] != "Demo_Device"}}

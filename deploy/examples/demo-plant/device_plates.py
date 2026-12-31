"""Device faceplates. Shared controls and the valve and motor specialisations."""

from devices import MODULES, parameters
from model import REASONS
from controls import alarms, button, buttons, case, heading, label, settings_tab, state, tab, trend, val


def manual(name, en, dutch, on, off, extra=""):
    allowed = "Hand and not Alloc" + extra
    return buttons(en, dutch, button(name, True, *on, allowed + " and not IL and not Storing"),
                   button(name, False, *off, allowed))


def lock_reason():
    # Ignore a stale number after the PLC clears the interlock.
    return state("Lock reason", "Blokkering",
                 case("not IL", "None", "Geen"),
                 *(case(f"IL and Reason == {no}", *texts) for no, texts in REASONS.items()),
                 case("IL", "Reason unknown", "Reden onbekend"))


def module_plate(template):
    key = template["name"]
    base = template["parent"] if template["parent"] != "Demo_Device" else key
    attrs = {a["name"]: a for m in MODULES if m["name"] in ("Demo_Device", base, key) for a in m["attributes"]}

    def read(name):
        a = attrs[name]
        return val(name, a["description"], a["description_i18n"]["nl"], 1 if a["data_type"] == "REAL" else 0)

    def adjust(name, en, dutch, allowed="Hand and not Alloc and not IL and not Storing", decimals=1):
        limits = attrs[name]["operate"]["limits"]
        return label(en, dutch, type="setpoint", attr=name, decimals=decimals, **limits, enabledWhen=[{"expr": allowed}])

    if base in ("Demo_Valve", "Demo_HandValve"):
        signals = ["Main1Auto", "Open", "IsOpen", "IsDicht"]
        detail = ["Main_Fault", "OpenFault", "CloseFault", "LossFault", "Cycles", "FaultCount"]
        main = state("Position", "Stand", case("IsOpen and IsDicht", "Conflicting limits", "Beide eindstanden", "@fault"),
                     case("IsOpen", "Open", "Open", "@active"), case("IsDicht", "Closed", "Dicht"),
                     case("not IsOpen and not IsDicht", "In transit", "Tussenstand"))
        if key == "Demo_HandValve":
            signals, detail = ["IsOpen", "IsDicht", "ExpectedOpen"], ["Mismatch"]
            controls = [state("Required", "Gevraagd", case("ExpectedOpen", "Open", "Open"),
                              case("not ExpectedOpen", "Closed", "Dicht"))]
        else:
            controls = [manual("ManMain1", "Valve", "Klep", ("Open", "Open"), ("Close", "Sluiten"))]
        if key == "Demo_Mixproof":
            for k, cmd, opposite, en, dutch in [
                ("UppSeat", "ManMain2UppSeat", "LowSeat", "Upper seat", "Boven"),
                ("LowSeat", "ManLowSeat", "UppSeat", "Lower seat", "Onder"),
            ]:
                controls.append(manual(cmd, en, dutch, ("Lift", "Lichten"), ("Lower", "Zakken"),
                                       " and not Open and not " + opposite))
                signals.extend([k, k + "_FB"])
                detail.extend([k + "_Fault", k + "_Cycles"])
    elif base == "Demo_Motor":
        signals = ["RunAuto", "Draait", "Fwd_FB"]
        detail = ["Fwd_Fault", "ThermalFault", "IsolatorOff", "Hours", "Starts"]
        main = state("Status", "Status", case("Draait and Fwd_FB", "Running", "Draait", "@active"),
                     case("Draait and not Fwd_FB", "Starting", "Start op", "@requested"),
                     case("not Draait and Fwd_FB", "Stopping", "Stopt"),
                     case("not Draait and not Fwd_FB", "Stopped", "Stil"))
        controls = [manual("ManRun", "Motor", "Motor", ("Start", "Start"), ("Stop", "Stop"))]
        if key == "Demo_Agitator":
            signals.extend(["Low", "LowSpeed_FB", "HighSpeed_FB", "Toerental"])
            controls.append(manual("ManLow", "Speed", "Toerental", ("Low", "Laag"), ("High", "Hoog"),
                                   " and Draait and not IL and not Storing"))
        if key == "Demo_Drive":
            signals.extend(["SP", "Toerental", "Current", "Power"])
            detail.insert(0, "FaultCode")
            controls.append(adjust("ManualSpeed", "Manual speed", "Handtoerental", decimals=0))
    elif base == "Demo_Measurement":
        signals = ["PV"] + (["Totaal"] if key == "Demo_Flow" else [])
        detail = ["Raw", "OutOfRange", "WireBreak"]
        main = val("PV", "Reading", "Meetwaarde", 1, big=True)
        controls = [adjust("ManualValue", "Manual value", "Handwaarde")]
    elif base == "Demo_Switch":
        signals, detail = ["Input", "Signaal"], ["Edges"]
        main = state("Signal", "Signaal", case("Signaal", "On", "Aan", "@active"), case("not Signaal", "Off", "Uit"))
        controls = [manual("ManualValue", "Set input", "Zet ingang", ("On", "Aan"), ("Off", "Uit"))]
    elif base == "Demo_ControlValve":
        main = val("PV", "Position", "Stand", 1, big=True)
        signals, detail = ["SP", "PV", "Deviation"], ["DeviationFault"]
        controls = [adjust("ManualValue", "Manual position", "Handstand")]
    elif base == "Demo_Controller":
        main = state("Loop", "Regeling", case("Actief", "Active", "Actief", "@active"),
                     case("not Actief", "Idle", "Rust"))
        signals, detail = ["SP", "PV", "CV", "PhaseSP", "Remote"], ["SignalFault"]
        free = "not Alloc and not IL and not Storing"
        controls = [
            buttons("Setpoint from", "Setpunt van",
                    button("Remote", True, "Phase", "Fase", free + " and not Remote"),
                    button("Remote", False, "Operator", "Operator", free + " and Remote")),
            adjust("OperatorSP", "Setpoint", "Setpunt", free + " and not Remote", 2),
            adjust("ManualValue", "Manual output", "Handwaarde"),
        ]
    elif base == "Demo_Counter":
        main = val("Totaal", "Total", "Totaal", 1, big=True)
        signals, detail = ["Totaal", "BatchTotal", "Flow"], ["PulseFault"]
        controls = [buttons("Reset", "Wis teller", *(
            button(k, True, text, dutch, "not Alloc and not IL") | {"confirm": True}
            for k, text, dutch in [("BatchReset", "Batch", "Batch"), ("TotalReset", "Total", "Totaal")]))]
    else:
        raise ValueError(key)
    feedback = [a for a in signals if a not in ("Signaal", main.get("attr"))]
    if base == "Demo_Switch":
        feedback.append("ManualValue")
    elif base == "Demo_Measurement":
        feedback.append("Raw")
    feedback.append("IL")
    params = parameters(template)
    return {"title": "{object}", "appliesTo": [key], "width": 960, "tabs": True, "sections": [
        tab("Control", "Bediening", main,
            state("Mode", "Bedrijf", case("Hand", "Manual", "Hand", "@manual"), case("not Hand", "Automatic", "Automaat")),
            state("Fault", "Storing", case("Storing", "Fault", "Storing", "@fault"), case("not Storing", "None", "Geen")),
            buttons("Switch to", "Schakel naar", button("ManMode", True, "Manual", "Hand", "not Hand and not Alloc and not IL"),
                    button("ManMode", True, "Automatic", "Automaat", "Hand")),
            *controls,
            buttons("Reset", "Herstel", button("AlarmReset", True, "Reset fault", "Reset storing", "Storing or UnAck_Fault")),
            heading("Availability", "Beschikbaarheid"),
            read("Alloc"), val("Owner", "Phase", "Fase"), lock_reason(),
            heading("Signals", "Signalen"), *map(read, feedback)),
        tab("Diagnostics", "Diagnose", read("UnAck_Fault"), read("HW_Fault"), *map(read, detail),
            read("Simulatie"), read("Onderdrukt"),
            buttons("Feedback", "Terugmelding", button("SimMode", True, "Simulate", "Simuleren", "not Simulatie and not Alloc"),
                    button("SimMode", True, "Field", "Veld", "Simulatie")),
            buttons("Alarms", "Alarmen", button("AlarmSupressMode", True, "Suppress", "Onderdrukken", "not Onderdrukt"),
                    button("AlarmSupressMode", True, "Restore", "Herstellen", "Onderdrukt"))),
        *([settings_tab(params)] if params else []), alarms(), trend(signals),
    ]}

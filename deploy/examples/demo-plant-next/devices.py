"""Control modules. Common signals at 0–7, process data at 8–39, settings at 40–79."""

from common import CONDITIONS, Setting as S, alarm, attr, nl, starts


def bit(name, byte, n, en, dutch, **extra):
    return attr(name, "BOOL", (byte, n), en, dutch, scan_group="fast", historize=True, **extra)


def cmd(name, n, function, status, en, dutch):
    return attr(name, "BOOL", (2, n), en, dutch, access="read_write", scan_group="fast",
                operate={"function": function, "confirm": "confirm" if function.startswith("mode.") else "none",
                         "status": status})


def module(name, en, dutch, attrs, parent="Demo_Device"):
    base = {"parent": parent} if parent else {"parameters": ["db", "base"]}
    return {"name": name, "description": en, "description_i18n": nl(dutch),
            "level": "control_module", **base, "attributes": attrs}


DEVICE = module("Demo_Device", "Control module", "Basisapparaat", [
    bit("Hand", 0, 0, "Manual", "Hand"),
    bit("Simulatie", 0, 1, "Simulated feedback", "Terugmelding gesimuleerd"),
    bit("Onderdrukt", 0, 2, "Alarms suppressed", "Alarmen onderdrukt"),
    bit("Storing", 0, 3, "Fault", "Storing", alarms=[alarm("FAULT", 300, "Device fault. Check diagnostics",
                                                         "Apparaatstoring. Bekijk diagnose")]),
    bit("UnAck_Fault", 0, 4, "Fault not acknowledged", "Onbevestigde storing"),
    bit("HW_Fault", 0, 5, "Hardware or bus fault", "Hardware- of busstoring"),
    bit("Alloc", 0, 6, "Allocated", "Toegewezen"),
    bit("IL", 0, 7, "Interlocked", "Vergrendeld"),
    attr("Owner", "INT", 4, "Assigned phase", "Toegewezen fase", text_list="Demo_Owner", sim_start="1"),
    attr("Reason", "INT", 6, "Lock reason", "Blokkeerreden", text_list=CONDITIONS, historize=True),
    cmd("ManMode", 0, "mode.manual", "Hand", "Toggle manual", "Hand omschakelen"),
    cmd("SimMode", 1, "mode.service", "Simulatie", "Toggle simulation", "Simulatie omschakelen"),
    cmd("AlarmSupressMode", 2, "mode.service", "Onderdrukt", "Toggle suppression", "Onderdrukking omschakelen"),
    cmd("AlarmReset", 3, "fault.reset", "Storing", "Reset fault", "Storing resetten"),
], None)

PARAMS = {
    "Demo_Valve": [
        S("OpenDelay", 40, "Open delay", "Open na", "s", 0.2, 0, 60, 1),
        S("CloseDelay", 44, "Close delay", "Sluit na", "s", 0.3, 0, 60, 1),
        S("OpenTimeout", 48, "Opening timeout", "Storing bij openen na", "s", 4, 0.5, 120, 1),
        S("CloseTimeout", 52, "Closing timeout", "Storing bij sluiten na", "s", 4, 0.5, 120, 1),
        S("LossTimeout", 56, "Position loss timeout", "Standverlies na", "s", 2, 0.1, 120, 1),
    ],
    "Demo_Motor": [
        S("StartDelay", 40, "Start delay", "Start na", "s", 1, 0, 120, 1),
        S("StopDelay", 44, "Stop delay", "Stop na", "s", 1, 0, 120, 1),
        S("RunTimeout", 48, "Feedback timeout", "Storing na", "s", 5, 0.5, 120, 1),
    ],
    "Demo_Measurement": [
        S("RangeMin", 40, "Range minimum", "Bereik onder", "", 0, -100, 1000, 1),
        S("RangeMax", 44, "Range maximum", "Bereik boven", "", 100, -99, 2000, 1),
        S("FilterTime", 48, "Filter time", "Filtertijd", "s", 1, 0, 60, 1),
        *(S("Limit" + code, 52 + i * 4, "Limit " + code, "Grens " + code, "", start, -100, 2000, 1)
          for i, (code, start) in enumerate(zip(("LL", "L", "H", "HH"), (1, 2, 8, 10)))),
        S("Hysteresis", 68, "Hysteresis", "Hysterese", "", 0.2, 0, 100, 1),
    ],
    "Demo_Switch": [
        S("OnDelay", 40, "On delay", "Aan na", "s", 0.5, 0, 60, 1),
        S("OffDelay", 44, "Off delay", "Uit na", "s", 0.5, 0, 60, 1),
        S("Invert", 48, "Invert (0/1)", "Omkeren (0/1)", "", 0, 0, 1, 0, "INT"),
    ],
}

VALVE = module("Demo_Valve", "On/off valve", "Aan-uitklep", [
    bit("Main1Auto", 8, 0, "PLC request", "PLC-opdracht"),
    bit("Open", 8, 1, "Output", "Uitgang"),
    bit("IsOpen", 8, 2, "Open feedback", "Eindstand open"),
    bit("IsDicht", 8, 3, "Closed feedback", "Eindstand dicht"),
    bit("Main_Fault", 8, 4, "Position fault", "Standstoring"),
    bit("OpenFault", 8, 5, "Failed to open", "Opent niet"),
    bit("CloseFault", 8, 6, "Failed to close", "Sluit niet"),
    bit("LossFault", 8, 7, "Position lost", "Stand verloren"),
    cmd("ManMain1", 4, "valve.operate", "Open", "Manual open", "Hand open"),
    attr("Cycles", "D_INT", 12, "Cycles", "Schakelingen"),
    attr("FaultCount", "D_INT", 16, "Faults", "Storingen"),
])
MOTOR = module("Demo_Motor", "Motor", "Motor", [
    bit("RunAuto", 8, 0, "PLC request", "PLC-opdracht"),
    bit("Draait", 8, 1, "Run output", "Uitgang draaien"),
    bit("Fwd_FB", 8, 2, "Run feedback", "Terugmelding draaien"),
    bit("Fwd_Fault", 8, 3, "Run fault", "Draaistoring"),
    bit("ThermalFault", 8, 4, "Thermal trip", "Thermische storing"),
    bit("IsolatorOff", 8, 5, "Local isolator off", "Werkschakelaar uit"),
    cmd("ManRun", 4, "motor.operate", "Draait", "Manual run", "Hand starten"),
    attr("Hours", "D_INT", 12, "Run hours", "Bedrijfsuren", unit="h"),
    attr("Starts", "D_INT", 16, "Starts", "Starts"),
])
MIXER = module("Demo_Agitator", "Two-speed agitator", "Roerwerk met twee snelheden", [
    bit("Low", 9, 0, "Low speed output", "Uitgang laag"),
    bit("LowSpeed_FB", 9, 1, "Low speed feedback", "Terugmelding laag"),
    bit("HighSpeed_FB", 9, 2, "High speed feedback", "Terugmelding hoog"),
    cmd("ManLow", 5, "motor.operate", "Low", "Manual low speed", "Hand laag toerental"),
    attr("Toerental", "INT", 20, "Speed", "Toerental", unit="rpm", historize=True),
], "Demo_Motor")
METER = module("Demo_Measurement", "Analogue input", "Analoge meting", [
    attr("PV", "REAL", 8, "Measured value", "Meetwaarde", historize=True, role="analog", log_deadband=0.05),
    attr("Raw", "INT", 12, "Raw input", "Ruwe ingang"),
    bit("OutOfRange", 14, 0, "Out of range", "Buiten bereik"),
    bit("WireBreak", 14, 1, "Wire break", "Draadbreuk"),
    attr("ManualValue", "REAL", 16, "Manual value", "Handwaarde", access="read_write",
         operate={"function": "mode.manual", "confirm": "confirm"}),
])
FLOW = module("Demo_Flow", "Intake flow meter", "Debietmeter ontvangst", [
    attr("Totaal", "REAL", 20, "Total", "Totaal", unit="m³", role="counter", historize=True),
], "Demo_Measurement")
SWITCH = module("Demo_Switch", "Digital input", "Digitale melding", [
    bit("Input", 8, 0, "Field input", "Veldingang"),
    bit("Signaal", 8, 1, "Delayed signal", "Vertraagd signaal"),
    attr("Edges", "D_INT", 12, "Transitions", "Schakelingen"),
    attr("ManualValue", "BOOL", (8, 2), "Manual value", "Handwaarde", access="read_write",
         operate={"function": "mode.manual", "confirm": "confirm"}),
])
MODULES = [DEVICE, VALVE, MOTOR, MIXER, METER, FLOW, SWITCH]
for template in MODULES:
    template["attributes"].extend(s.attribute() for s in PARAMS.get(template["name"], []))


def equipment(tanks):
    def add(tag, template, slot, en, dutch, parent="Intake", unit=None, **values):
        key = template["name"]
        settings = PARAMS[key if key in PARAMS else template["parent"]]
        overrides = starts(settings, **values)
        if unit:
            for field in ["PV", "ManualValue", *(s.name for s in settings if not s.unit)]:
                overrides.setdefault(field, {})["unit"] = unit
        return {"name": tag, "template": key, "description": en, "description_i18n": nl(dutch), "device": "PLC1",
                "parent": parent, "parameters": {"db": "110", "base": str(slot * 96)}, "overrides": overrides}

    yield add("PU100010", MOTOR, 0, "Intake pump", "Ontvangstpomp", Hours=932, Starts=302)
    yield add("FT100020", FLOW, 1, "Intake flow", "Debiet ontvangst", unit="m³/h",
              PV=32, Totaal=8240, LimitL=5, LimitH=55, LimitHH=65)
    yield add("TT100030", METER, 2, "Intake temperature", "Temperatuur ontvangst", unit="°C", PV=4.8)
    yield add("PU100050", MOTOR, 3, "Pump to pasteuriser", "Pomp naar pasteur")
    yield add("PV100031", VALVE, 4, "Ice water inlet", "Inlaat ijswater")
    yield add("PV100040", VALVE, 5, "First product to drain", "Eerste product naar riool")
    yield add("TS100031", SWITCH, 8, "Cooling demand", "Koelvraag")
    for n in (1, 2):
        yield add(f"PV10000{n}", VALVE, 5 + n, f"Bay {n}", f"Losplaats {n}")
    for n in (1, 2, 3):
        stem, slot = f"100{n}", n * 10
        tank = "TA" + stem + "00"
        for no, en, dutch in ((1, "Inlet", "Inlaat"), (2, "Outlet", "Uitlaat"),
                              (4, "CIP supply", "CIP-aanvoer"), (5, "CIP return", "CIP-retour")):
            yield add(f"PV{stem}0{no}", VALVE, slot + no, f"{en} {tank}", f"{dutch} {tank}", tank,
                      Cycles=800 + slot + no, FaultCount=2)
        yield add(f"RW{stem}03", MIXER, slot + 3, f"Agitator {tank}", f"Roerwerk {tank}", tank)
        yield add(f"PV{stem}09", VALVE, slot + 9, f"Jacket inlet {tank}", f"Koelklep {tank}", tank)
        # New slots beyond the existing tank groups. Each instrument has its own PLC address.
        initial = tanks[tank]["overrides"]
        yield add(f"LT{stem}10", METER, 40 + 2 * n, f"Level {tank}", f"Niveau {tank}", tank, "%",
                  PV=initial["Level"]["sim_start"], LimitLL=2, LimitL=10, LimitH=92, LimitHH=95)
        yield add(f"TT{stem}11", METER, 41 + 2 * n, f"Temperature {tank}", f"Temperatuur {tank}", tank, "°C",
                  PV=initial["Temp"]["sim_start"], RangeMin=-10, LimitL=2, LimitH=6, LimitHH=8)
        for no, prefix, en, dutch in ((6, "LSHH", "High-high", "Hoog-hoog"), (7, "LSH", "High", "Hoog"),
                                      (8, "LSL", "Low", "Laag")):
            yield add(f"{prefix}{stem}0{no}", SWITCH, slot + no, f"{en} {tank}", f"{dutch} {tank}", tank)

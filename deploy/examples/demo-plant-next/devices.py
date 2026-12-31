"""Control modules. Common signals at 0–7, process data at 8–39, settings and drive speed at 40–83."""

from common import CONDITIONS, Setting as S, alarm, attr, nl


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
        S("Invert", 48, "Invert", "Omkeren", "", 0, 0, 1, 0, "INT"),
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
         operate={"function": "mode.manual", "confirm": "confirm", "limits": {"min": -50, "max": 200}}),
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
MIXPROOF = module("Demo_Mixproof", "Double seat valve", "Dubbelzittingsklep", [
    cmd("ManMain2UppSeat", 5, "valve.operate", "UppSeat", "Lift upper seat", "Boven lichten"),
    cmd("ManLowSeat", 6, "valve.operate", "LowSeat", "Lift lower seat", "Onder lichten"),
], "Demo_Valve")
PARAMS["Demo_Mixproof"] = []
for i, (k, en, dutch) in enumerate((("UppSeat", "Upper", "Boven"), ("LowSeat", "Lower", "Onder"))):
    MIXPROOF["attributes"].extend([
        bit(k, 9, 3*i, en + " output", dutch + " uitgang"),
        bit(k + "_FB", 9, 3*i+1, en + " lifted", dutch + " gelicht"),
        bit(k + "_Fault", 9, 3*i+2, en + " seat fault", dutch + " storing"),
        attr(k + "_Cycles", "D_INT", 20+4*i, en + " cycles", dutch + " cycli"),
    ])
    PARAMS["Demo_Mixproof"].extend([
        S(k + "_LiftTime", 60+12*i, en + " lift time", dutch + " lichttijd", "s", 2, 0.1, 15, 1),
        S(k + "_Timeout", 64+12*i, en + " timeout", dutch + " storing na", "s", 4, 0.5, 30, 1),
        S(k + "_CloseTime", 68+12*i, en + " close time", dutch + " sluit na", "s", 1, 0.1, 15, 1),
    ])


def real(name, byte, en, dutch, unit, function=None, limits=(0, 100)):
    control = {}
    if function:
        control = {"access": "read_write", "operate": {"function": function, "confirm": "confirm",
                                                        "limits": {"min": limits[0], "max": limits[1]}}}
    return attr(name, "REAL", byte, en, dutch, unit=unit, historize=True, **control)


MODULATING = module("Demo_ControlValve", "Control valve", "Regelklep", [
    real("SP", 8, "Requested", "Gevraagd", "%"), real("PV", 12, "Position", "Stand", "%"),
    real("Deviation", 16, "Deviation", "Afwijking", "%"),
    real("ManualValue", 20, "Manual position", "Handstand", "%", "valve.operate"),
    bit("DeviationFault", 24, 0, "Position error", "Standfout"),
])
PARAMS["Demo_ControlValve"] = [
    S("RangeMin", 40, "Lower limit", "Ondergrens", "%", 0, 0, 99),
    S("RangeMax", 44, "Upper limit", "Bovengrens", "%", 100, 1, 100),
    S("MaxDeviation", 48, "Max. error", "Max. afwijking", "%", 5, 0.1, 50, 1),
    S("DeviationTime", 52, "Delay", "Storing na", "s", 5, 0.1, 60, 1),
]
HANDVALVE = module("Demo_HandValve", "Monitored hand valve", "Handklep met melding", [
    bit("IsOpen", 8, 0, "Open", "Open"), bit("IsDicht", 8, 1, "Closed", "Dicht"),
    bit("ExpectedOpen", 8, 2, "Open required", "Open vereist"),
    bit("Mismatch", 8, 3, "Wrong position", "Verkeerde stand"),
])
DRIVE = module("Demo_Drive", "Variable speed drive", "Geregelde motor", [
    real("SP", 20, "Speed request", "Gevraagd", "rpm"),
    real("Toerental", 24, "Speed", "Toerental", "rpm"),
    real("Current", 28, "Current", "Stroom", "A"), real("Power", 32, "Power", "Vermogen", "kW"),
    attr("FaultCode", "INT", 36, "Drive fault", "Foutcode", text_list="Demo_DriveFault", historize=True, sim_start="1"),
    real("ManualSpeed", 56, "Manual speed", "Handtoerental", "rpm", "motor.operate", (0, 6500)),
], "Demo_Motor")
PARAMS["Demo_Drive"] = [
    S("MinSpeed", 60, "Minimum", "Minimum", "rpm", 300, 0, 6500),
    S("MaxSpeed", 64, "Maximum", "Maximum", "rpm", 2900, 100, 6500),
    S("RampTime", 68, "Ramp time", "Aanlooptijd", "s", 8, 0.5, 300, 1),
]
PID = module("Demo_Controller", "PID controller", "PID-regelaar", [
    real("SP", 8, "Setpoint", "Setpunt", ""), real("PV", 12, "Measurement", "Meting", ""),
    real("CV", 16, "Output", "Uitsturing", "%"), bit("Actief", 20, 0, "Active", "Actief"),
    bit("Remote", 20, 1, "Phase setpoint", "Fasesetpunt", access="read_write",
        operate={"function": "mode.manual", "confirm": "confirm"}),
    real("PhaseSP", 24, "Phase setpoint", "Fasesetpunt", ""),
    real("OperatorSP", 28, "Local setpoint", "Eigen setpunt", "", "value.write", (0, 150)),
    real("ManualValue", 32, "Manual output", "Handwaarde", "%", "mode.manual"),
    bit("SignalFault", 20, 2, "Signal fault", "Signaalfout"),
])
PARAMS["Demo_Controller"] = [
    S("Gain", 40, "Gain P", "Versterking P", "", 2, 0, 100, 2),
    S("Integral", 44, "Integral I", "I-tijd", "s", 30, 0, 600, 1),
    S("Derivative", 48, "Derivative D", "D-tijd", "s", 0, 0, 120, 1),
    S("MinOutput", 52, "Output min.", "Uitgang min.", "%", 0, 0, 100),
    S("MaxOutput", 56, "Output max.", "Uitgang max.", "%", 100, 0, 100),
]
COUNTER = module("Demo_Counter", "Totaliser", "Teller", [
    real("Totaal", 8, "Total", "Totaal", "l") | {"role": "counter"},
    real("BatchTotal", 12, "Batch total", "Batchtotaal", "l") | {"role": "counter"},
    real("Flow", 16, "Flow", "Debiet", "m³/h"), bit("PulseFault", 20, 0, "Pulse loss", "Pulsverlies"),
    cmd("BatchReset", 4, "value.write", "BatchTotal", "Reset batch", "Batch wissen"),
    cmd("TotalReset", 5, "value.write", "Totaal", "Reset total", "Totaal wissen"),
])
PARAMS["Demo_Counter"] = [S("PerPulse", 40, "Per pulse", "Per puls", "l", 1, 0.01, 100, 2)]
MODULES = [DEVICE, VALVE, MOTOR, MIXER, METER, FLOW, SWITCH, MIXPROOF, MODULATING, HANDVALVE, DRIVE, PID, COUNTER]
for template in MODULES:
    template["attributes"].extend(s.attribute() for s in PARAMS.get(template["name"], []))


def parameters(template):
    return PARAMS.get(template.get("parent"), []) + PARAMS.get(template["name"], [])

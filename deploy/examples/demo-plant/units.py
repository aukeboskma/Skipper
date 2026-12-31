"""Plant inventory and the readings on the unit overview, in PLC byte order."""

from common import alarm, attr

# name, area, type, DB, EN, NL, initial readings and recipe differences
UNITS = [
    ("PL100001", "Intake", "Bay", 111, "Bay 1", "Losplaats 1", dict(Flow=32, Temp=5.1, Connected="true")),
    ("PL100002", "Intake", "Bay", 112, "Bay 2", "Losplaats 2", dict(Flow=28, Temp=4.8, Connected="true", Unload_Flow=28)),
    ("TA150100", "Pasteurising", "Balance", 151, "Balance tank", "Voorloopbak", dict(Level=56, Temp=5.1, Product="RM")),
    ("WW150100", "Pasteurising", "Pasteuriser", 152, "Pasteuriser", "Pasteur", dict(
        Temp=74.2, Flow=18, ReturnTemp=4.5, DeltaP=0.6, HoldTime=20, Diverted="true", Total=425, Product="PM")),
    ("SE160100", "Separation", "Separator", 161, "Separator", "Separator", dict(
        Fat=3.5, Temp=5, Speed=0, Product="CR")),
    ("DL200100", "Storage", "Dispatch", 204, "Dispatch", "Aflevering", dict(
        Flow=0, Temp=4, Connected="true", Product="PM")),
    ("CI400100", "Cleaning", "Station", 401, "CIP station", "CIP-station", dict(
        Ready="true", Temp=72, Conductivity=45, Return1=68, Return2=66, Flow1=0, Flow2=0, Product="CIP")),
    ("TA400200", "Cleaning", "Solution", 402, "Caustic tank", "Loogtank", dict(
        Level=68, Temp=67, Product="NaOH", Dose_SP=45)),
    ("TA400300", "Cleaning", "Solution", 403, "Acid tank", "Zuurtank", dict(
        Level=55, Temp=52, Product="Acid", Dose_SP=28, Heat_SP=55)),
    ("TA400400", "Cleaning", "Water", 404, "Rinse water tank", "Spoelwatertank", dict(
        Level=72, Temp=18, Product="H2O")),
    ("UT450100", "Utilities", "Utilities", 451, "Utilities", "Hulpstoffen", dict(
        Temp=1.2, SteamPressure=6.1, AirPressure=6.8)),
]

# Product tanks share the same 7 phases. Two other tanks demonstrate local step lists.
# name, area, DB, EN, NL, product, level, temperature, quality, lists, settings
TANKS = [
    ("TA100100", "Intake", 101, "Raw milk tank 1", "Rauwemelktank 1", "RM", 35, 5.2, 2, {}, dict(SampleTemp=6.4)),
    ("TA100200", "Intake", 102, "Raw milk tank 2", "Rauwemelktank 2", "RM", 60, 4.8, 3,
     {"Fill": "Demo_Fill_Slow"}, dict(Fill_MaxLevel=85, Fill_DrainTime=20, Empt_EmptyDelay=30, Empt_FlushAmount=200)),
    ("TA100300", "Intake", 103, "Raw milk tank 3", "Rauwemelktank 3", "RM", 18, 4.5, 1, {}, {}),
    ("TA160200", "Separation", 162, "Cream tank", "Roomtank", "CR", 27, 5, 2,
     {"Fill": "Demo_Cream_Fill"}, dict(QC_FatMin=35, QC_FatMax=45, QC_ProteinMin=1.5, SampleFat=40, SampleProtein=2.2)),
    ("TA200100", "Storage", 201, "Storage tank 1", "Opslagtank 1", "PM", 88, 4.4, 3,
     {"Empt": "Demo_Dispatch_Empty"}, {}),
    ("TA200200", "Storage", 202, "Storage tank 2", "Opslagtank 2", "PM", 42, 4.1, 1, {}, {}),
    ("TA200300", "Storage", 203, "Storage tank 3", "Opslagtank 3", "PM", 0.5, 4.2, 1, {}, {}),
]


def reading(name, byte, en, dutch, unit):
    return attr(name, "REAL", byte, en, dutch, unit=unit, historize=True, role="analog", log_deadband=0.05)


def flag(name, bit, en, dutch):
    return attr(name, "BOOL", (14, bit), en, dutch, historize=True)


# Non-vessel units use 0..11, 14 and 82..99 for process readings, leaving batch fields untouched.
HOSE = [reading("Flow", 0, "Flow", "Debiet", "m³/h"), reading("Temp", 4, "Temperature", "Temperatuur", "°C"),
        flag("Connected", 0, "Hose connected", "Slang vast")]
READINGS = {
    "Bay": HOSE,
    "Dispatch": HOSE,
    "Pasteuriser": [
        reading("Temp", 0, "Holding tube", "Houderbuis", "°C"), reading("Flow", 4, "Flow", "Debiet", "m³/h"),
        reading("DeltaP", 8, "Pressure margin", "Drukverschil", "bar"),
        reading("HoldTime", 82, "Holding time", "Houdtijd", "s"), reading("ReturnTemp", 86, "Outlet", "Uitlaat", "°C"),
        flag("Diverted", 0, "Diverted", "In omloop"),
        reading("Total", 90, "Total", "Totaal", "m³") | {"role": "counter"}],
    "Separator": [reading("Fat", 0, "Milk fat", "Melkvet", "%"), reading("Speed", 4, "Bowl speed", "Trommel", "rpm"),
                  reading("Temp", 8, "Cream outlet", "Room uit", "°C")],
    "Station": [
        reading("Temp", 0, "Supply", "Aanvoer", "°C"), reading("Conductivity", 4, "Conductivity", "Geleiding", "mS/cm"),
        flag("Ready", 0, "Ready", "Gereed"),
        reading("Flow1", 82, "Flow 1", "Debiet 1", "m³/h"), reading("Return1", 86, "Return 1", "Retour 1", "°C"),
        flag("Selected1", 1, "Circuit 1", "Circuit 1"),
        reading("Flow2", 90, "Flow 2", "Debiet 2", "m³/h"), reading("Return2", 94, "Return 2", "Retour 2", "°C"),
        flag("Selected2", 2, "Circuit 2", "Circuit 2"),
        *(attr(f"Circuit{n}_Target", {"STRING": 10}, 200 + 12*n, f"Target {n}", f"Bestemming {n}",
               sim_start="", historize=True) for n in (1, 2))],
    "Utilities": [reading("Temp", 0, "Ice water", "IJswater", "°C"), reading("SteamPressure", 4, "Steam", "Stoom", "bar"),
                  reading("AirPressure", 8, "Air", "Perslucht", "bar")],
}

# The alarm reflects an actual trip, so a cold idle line does not raise an alarm.
for group, en, dutch in [
    ("Pasteuriser", "Forward flow inhibited", "Doorvoer geblokkeerd"),
    ("Separator", "Separator trip", "Separator uitgevallen"),
    ("Station", "CIP supply fault", "Storing CIP-aanvoer"),
    ("Utilities", "Utility supply lost", "Hulpstof weggevallen"),
]:
    READINGS[group].append(flag("Trip", 3, "Trip", "Uitval") | {"alarms": [alarm("TRIP", 300, en, dutch)]})

"""Process units. Phase keys also form the prefixes of their PLC aliases."""

from common import Setting as S

AREAS = {
    "Intake": (10, "Raw milk intake", "Ontvangst rauwe melk"),
    "Pasteurising": (15, "Pasteurising", "Pasteurisatie"),
    "Separation": (16, "Separation", "Scheiden"),
    "Storage": (20, "Storage and dispatch", "Opslag en aflevering"),
    "Cleaning": (40, "Cleaning", "Reiniging"),
    "Utilities": (45, "Utilities", "Hulpstoffen"),
}


def plc(section):
    return "PLC2" if section >= 40 else "PLC1"


# The order here is also the order on the unit board. The byte offsets of
# existing milk tank phases are independent of their presentation order.
GROUPS = {
    "Balance": ("Fill", "Empt", "CIP", "Maint"),
    "Solution": ("Fill", "Heat", "Dose", "Empt", "Maint"),
    "Water": ("Fill", "Empt", "Maint"),
    "Bay": ("Unload",),
    "Dispatch": ("Deliver",),
    "Pasteuriser": ("Start", "Ster", "Water", "Prod", "CIP"),
    "Separator": ("Spin", "Separate", "Flush", "CIP"),
    "Station": ("Prepare", "Circuit1", "Circuit2", "Recover"),
    "Utilities": ("Ice", "Steam", "Air"),
}

# Local names are kept short for the unit board. Separate programs with the
# same operator name (e.g. milk and cream production) have their own lists.
PROGRAMS = {
    "Heat": ("Heat", "Verwarmen", [103, 405], [309, 320, 311], [
        ("Start circulation", "Circulatie starten"), ("Heat solution", "Vloeistof verwarmen"),
        ("Maintain temperature", "Temperatuur houden")]),
    "Dose": ("Adjust strength", "Doseren", [103, 502], [321, 322, 311], [
        ("Measure conductivity", "Geleidbaarheid meten"), ("Dose", "Doseren"),
        ("Mix and check", "Mengen en controleren")]),
    "Unload": ("Unload", "Lossen", [402, 406, 311], [304, 403, 312, 402, 311], [
        ("Check coupling", "Koppeling controleren"), ("Start intake pump", "Ontvangstpomp starten"),
        ("Unload to tank", "Naar tank lossen"), ("Drain hose", "Slang legen")]),
    "Deliver": ("Deliver", "Afleveren", [401, 406, 311], [303, 403, 312, 311], [
        ("Check destination", "Bestemming controleren"), ("Start delivery", "Aflevering starten"),
        ("Measure delivery", "Aflevering meten"), ("Clear line", "Leiding legen")]),
    "Start": ("Start up", "Opstarten", [203, 311, 405, 407], [315, 403, 311], [
        ("Fill balance tank", "Voorloopbak vullen"), ("Start product pump", "Productpomp starten"),
        ("Prove circulation", "Circulatie controleren")]),
    "Ster": ("Sterilise", "Steriliseren", [203, 405, 311], [309, 320, 403, 311], [
        ("Heat with water", "Met water opwarmen"), ("Hold temperature", "Temperatuur vasthouden"),
        ("Check holding time", "Houdtijd controleren")]),
    "Water": ("Circulate water", "Watercirculatie", [203, 407], [315, 403, 311], [
        ("Select water", "Water kiezen"), ("Circulate", "Circuleren"), ("Check outlet", "Uitlaat controleren")]),
    "Prod": ("Produce", "Productie", [203, 401, 402, 404, 405, 311], [309, 315, 316, 317, 318, 403, 311], [
        ("Displace water", "Water verdringen"), ("Regenerate heat", "Warmte terugwinnen"),
        ("Heat and hold", "Verhitten en warmhouden"), ("Cool product", "Product koelen"),
        ("Forward to storage", "Naar opslag sturen"), ("Displace product", "Product verdringen")]),
    "Spin": ("Run up", "Optoeren", [203, 408, 311], [319, 323, 311], [
        ("Close bowl", "Trommel sluiten"), ("Accelerate", "Optoeren"), ("Check speed", "Toerental controleren")]),
    "Separate": ("Separate", "Scheiden", [203, 401, 402, 404, 311], [319, 323, 324, 403, 311], [
        ("Admit milk", "Melk toelaten"), ("Separate cream", "Room afscheiden"),
        ("Standardise fat", "Vet regelen"), ("Cool cream", "Room koelen")]),
    "Flush": ("Flush", "Spoelen", [407, 203], [319, 403, 311], [
        ("Displace milk", "Melk verdringen"), ("Rinse bowl", "Trommel spoelen"), ("Run down", "Uitlopen")]),
    "Prepare": ("Prepare solutions", "Voorbereiden", [405, 407, 311], [320, 321, 322, 311], [
        ("Check levels", "Niveaus controleren"), ("Heat", "Verwarmen"), ("Check strength", "Concentratie controleren")]),
    "Recover": ("Recover", "Terugwinnen", [402, 311], [322, 506, 507], [
        ("Check return", "Retour meten"), ("Select tank", "Tank kiezen"), ("Collect return", "Retour opvangen")]),
    "Ice": ("Ice water", "IJswater", [311], [309, 325, 403], [
        ("Start pump", "Pomp starten"), ("Cool water", "Water koelen"), ("Maintain supply", "Aanvoer bewaken")]),
    "Steam": ("Steam", "Stoom", [311, 408], [326, 327], [
        ("Open supply", "Aanvoer openen"), ("Control pressure", "Druk regelen")]),
    "Air": ("Air", "Perslucht", [311], [327, 328], [
        ("Start compressor", "Compressor starten"), ("Maintain pressure", "Druk houden")]),
}
for n in (1, 2):
    PROGRAMS[f"Circuit{n}"] = (f"Circuit {n}", f"Circuit {n}", [501, 502, 407, 311],
                               [503, 504, 505, 506, 507, 508, 311], [
        ("Select circuit", "Circuit kiezen"), ("Pre-rinse", "Voorspoelen"), ("Caustic", "Loog"),
        ("Rinse", "Tussenspoelen"), ("Acid", "Zuur"), ("Final rinse", "Naspoelen"), ("Drain", "Uitlekken")])

# Keep each parameter group separate from existing product tank settings and phase slots.
SETPOINTS = {
    "Heat": [S("Heat_SP", 82, "Temperature", "Temperatuur", "°C", 65, 20, 85, 1)],
    "Dose": [S("Dose_SP", 86, "Conductivity", "Geleiding", "mS/cm", 45, 1, 100, 1)],
    "Unload": [S("Unload_Flow", 100, "Intake flow", "Debiet", "m³/h", 30, 5, 50, 1)],
    "Deliver": [S("Deliver_Flow", 100, "Delivery flow", "Debiet", "m³/h", 22, 5, 50, 1)],
    "Start": [S("Start_Level", 100, "Balance level", "Bakniveau", "%", 60, 10, 90)],
    "Ster": [S("Ster_SP", 104, "Temperature", "Temperatuur", "°C", 90, 60, 100, 1),
             S("Ster_Time", 108, "Time at setpoint", "Houdtijd", "min", 15, 1, 60)],
    "Water": [S("Water_Flow", 112, "Water flow", "Waterdebiet", "m³/h", 15, 2, 30, 1)],
    "Prod": [S("Prod_SP", 116, "Temperature", "Temperatuur", "°C", 74, 65, 90, 1),
             S("Prod_Hold", 120, "Holding time", "Houdtijd", "s", 20, 5, 90),
             S("Prod_Flow", 124, "Flow", "Debiet", "m³/h", 18, 5, 30, 1),
             S("Prod_DP", 128, "Pressure margin", "Drukverschil", "bar", 0.3, 0.1, 2, 1)],
    "Spin": [S("Spin_Speed", 100, "Bowl speed", "Toerental", "rpm", 5500, 1000, 6500)],
    "Separate": [S("Separate_Fat", 104, "Milk fat", "Melkvet", "%", 3.5, 0.1, 5, 2),
                 S("Separate_Temp", 108, "Cream outlet", "Room uit", "°C", 5, 1, 10, 1)],
    "Flush": [S("Flush_Time", 112, "Rinse time", "Spoeltijd", "s", 120, 10, 600)],
    "Prepare": [S("Prepare_Temp", 100, "Wash temperature", "Wastemp.", "°C", 70, 30, 85, 1)],
    "Recover": [S("Recover_Min", 104, "Min. conductivity", "Min. geleiding", "mS/cm", 20, 1, 80, 1)],
    "Ice": [S("Ice_SP", 100, "Supply", "Aanvoer", "°C", 1.2, 0, 8, 1)],
    "Steam": [S("Steam_SP", 104, "Pressure", "Druk", "bar", 6, 1, 10, 1)],
    "Air": [S("Air_SP", 108, "Pressure", "Druk", "bar", 6.8, 4, 10, 1)],
}
for n, b in ((1, 112), (2, 132)):
    k = f"Circuit{n}"
    SETPOINTS[k] = [
        S(k + "_Program", b, "CIP program", "CIP-programma", "", 1, 0, 2, 0, "INT", "Demo_Programs"),
        S(k + "_Flow", b + 4, "Flow", "Debiet", "m³/h", 24, 5, 50, 1),
        S(k + "_Time", b + 8, "Wash time", "Wastijd", "min", 20, 1, 90),
        S(k + "_Temp", b + 12, "Return min.", "Retour min.", "°C", 65, 20, 85, 1),
    ]

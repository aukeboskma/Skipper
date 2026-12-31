"""Control modules. Each section owns a separate slot range."""

from common import nl, starts
from devices import (COUNTER, DRIVE, FLOW, HANDVALVE, METER, MIXER, MIXPROOF, MODULATING,
                     MOTOR, PID, SWITCH, VALVE, parameters)
from process import plc


def equipment(tanks):
    def add(tag, template, slot, en, dutch, parent="Intake", unit=None, **values):
        key = template["name"]
        settings = parameters(template)
        overrides = starts(settings, **values)
        if unit and template is PID:
            for field in ("PV", "SP", "PhaseSP", "OperatorSP"):
                overrides.setdefault(field, {})["unit"] = unit
        elif unit:
            for field in ["PV", "ManualValue", *(s.name for s in settings if not s.unit)]:
                overrides.setdefault(field, {})["unit"] = unit
        section = int(tag[-6:-4])
        return {"name": tag, "template": key, "description": en, "description_i18n": nl(dutch), "device": plc(section),
                "parent": parent, "parameters": {"db": str(100 + section), "base": str(slot * 96)}, "overrides": overrides}

    yield add("PU100010", MOTOR, 0, "Intake pump", "Ontvangstpomp", "PL100001", Hours=932, Starts=302)
    yield add("FT100020", FLOW, 1, "Intake flow", "Debiet ontvangst", "PL100001", unit="m³/h",
              PV=32, Totaal=8240, LimitL=5, LimitH=55, LimitHH=65)
    yield add("TT100030", METER, 2, "Intake temperature", "Temperatuur ontvangst", unit="°C", PV=4.8)
    yield add("PU100050", MOTOR, 3, "Pump to pasteuriser", "Pomp naar pasteur")
    yield add("PV100031", VALVE, 4, "Ice water inlet", "Inlaat ijswater")
    yield add("PV100040", VALVE, 5, "First product to drain", "Eerste product naar riool")
    yield add("TS100031", SWITCH, 8, "Cooling demand", "Koelvraag")
    for n in (1, 2):
        yield add(f"PV10000{n}", VALVE, 5 + n, f"Bay {n}", f"Losplaats {n}", f"PL10000{n}")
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

    def meter(tag, slot, parent, en, dutch, unit, value, limits, span=100):
        ll, low, high, hh = limits
        return add(tag, METER, slot, en, dutch, parent, unit, PV=value, RangeMax=span,
                   LimitLL=ll, LimitL=low, LimitH=high, LimitHH=hh)

    # Each intake lane has independent pumping and metering upstream of three inlets.
    yield add("PU100011", MOTOR, 48, "Intake pump 2", "Ontvangstpomp 2", "PL100002")
    yield add("FT100021", FLOW, 49, "Bay 2 flow", "Debiet losplaats 2", "PL100002", "m³/h",
              PV=28, Totaal=7200, LimitL=5, LimitH=55, LimitHH=65)
    for n in (1, 2, 3):
        name = f"TA100{n}00"
        yield add(f"PV100{n}12", VALVE, 49+n, "Bay 2 inlet " + name, "Inlaat losplaats 2 " + name, name)

    # Storage and cream use the same local numbering as the raw milk tanks.
    for name in ("TA160200", "TA200100", "TA200200", "TA200300"):
        stem, slot = name[2:6], int(name[5]) * 10
        for n, device, en, dutch in [
            (1, MIXPROOF, "Inlet", "Inlaat"), (2, MIXPROOF, "Outlet", "Uitlaat"),
            (3, MIXER, "Agitator", "Roerwerk"), (4, VALVE, "CIP supply", "CIP-aanvoer"),
            (5, VALVE, "CIP return", "CIP-retour"), (9, VALVE, "Jacket inlet", "Koelklep"),
        ]:
            tag = ("RW" if n == 3 else "PV") + stem + f"0{n}"
            yield add(tag, device, slot+n, en + " " + name, dutch + " " + name, name)
        data = tanks[name]["overrides"]
        yield meter("LT" + stem + "10", slot+6, name, "Level", "Niveau", "%", data["Level"]["sim_start"], (2, 10, 92, 95))
        yield meter("TT" + stem + "11", slot+7, name, "Temperature", "Temperatuur", "°C", data["Temp"]["sim_start"], (1, 2, 6, 8))

    pa = "WW150100"
    yield meter("LT150110", 0, "TA150100", "Balance tank level", "Niveau voorloopbak", "%", 56, (5, 15, 85, 95))
    yield add("PU150120", DRIVE, 1, "Product pump", "Productpomp", pa, SP=1450, ManualSpeed=1200)
    yield meter("FT150130", 2, pa, "Product flow", "Productdebiet", "m³/h", 18, (1, 5, 25, 30))
    yield meter("TT150150", 3, pa, "After regeneration", "Na regeneratie", "°C", 55, (10, 25, 65, 75))
    yield meter("TT150160", 4, pa, "Holding temperature", "Temperatuur houderbuis", "°C", 74.2, (69, 72, 78, 82), 120)
    yield add("TIC150160", PID, 5, "Holding temperature", "Temperatuurregeling", pa, "°C",
              SP=74, PV=74.2, CV=42, PhaseSP=74, OperatorSP=74, Remote="true", Actief="true")
    yield meter("TT150170", 6, pa, "Outlet temperature", "Uitlaattemperatuur", "°C", 4.5, (1, 2, 6, 8))
    yield add("CV150180", MODULATING, 7, "Steam valve", "Stoomklep", pa, SP=42, PV=41.8, Deviation=0.2)
    yield add("PV150190", VALVE, 8, "Diversion, open to storage", "Omloop, open naar opslag", pa)
    yield add("PU150200", MOTOR, 9, "Hot water pump", "Heetwaterpomp", pa)
    yield meter("PT150210", 10, pa, "Product pressure", "Productdruk", "bar", 3.2, (1, 2, 5, 6), 10)
    yield meter("PDT150211", 11, pa, "Pressure across regenerator", "Drukverschil regeneratie", "bar", 0.6,
                (0.1, 0.3, 1.5, 2), 3)
    yield add("PV150220", MIXPROOF, 12, "Product or CIP", "Product of CIP", pa)

    se = "SE160100"
    yield add("MO160101", DRIVE, 0, "Bowl drive", "Trommelaandrijving", se, SP=5500, ManualSpeed=3000,
              MinSpeed=1000, MaxSpeed=6500, RampTime=120)
    yield meter("AT160110", 1, se, "Milk fat", "Melkvet", "%", 3.5, (2, 3.3, 3.7, 4), 10)
    yield add("AIC160110", PID, 2, "Fat control", "Vetregeling", se, "%", SP=3.5, PhaseSP=3.5, OperatorSP=3.5,
              PV=3.5, CV=38, Remote="false", Actief="true")
    yield add("CV160111", MODULATING, 3, "Cream blend", "Room bijmengen", se, PV=38, SP=38)
    yield meter("TT160120", 4, se, "Cream cooler outlet", "Na roomkoeler", "°C", 5, (1, 2, 6, 8))
    yield add("PV160121", VALVE, 5, "Cream cooler water", "Water roomkoeler", se)
    yield add("PU160130", MOTOR, 6, "Cream pump", "Roompomp", se)

    dl = "DL200100"
    yield add("PU200010", DRIVE, 0, "Delivery pump", "Afleverpomp", dl, SP=1700, ManualSpeed=1200)
    yield meter("FT200020", 1, dl, "Delivery flow", "Afleverdebiet", "m³/h", 0, (1, 5, 45, 50))
    yield meter("TT200030", 2, dl, "Delivery temperature", "Aflevertemperatuur", "°C", 4, (1, 2, 6, 8))
    yield add("FQ200021", COUNTER, 3, "Delivery total", "Afleverteller", dl, Totaal=182400, BatchTotal=0, Flow=0)
    yield add("HV200040", HANDVALVE, 4, "Hose isolation", "Afsluiter slang", dl, IsDicht="true")

    ci = "CI400100"
    yield add("PU400201", MOTOR, 0, "Caustic dosing", "Loogdosering", "TA400200")
    yield add("PU400301", MOTOR, 1, "Acid dosing", "Zuurdosering", "TA400300")
    yield add("CV400110", MODULATING, 2, "Heater steam", "Stoom verwarmer", ci, SP=28, PV=28)
    yield add("TIC400110", PID, 3, "Wash temperature", "Wastemperatuur", ci, "°C",
              SP=70, PV=72, PhaseSP=70, OperatorSP=70, CV=28, Remote="true", Actief="true")
    for n, slot in ((1, 4), (2, 9)):
        stem = f"400{n+4}"
        yield add("PU" + stem + "01", DRIVE, slot, f"Supply {n}", f"Aanvoer {n}", ci, SP=1800, ManualSpeed=1200)
        yield add("PU" + stem + "02", MOTOR, slot+1, f"Return {n}", f"Retour {n}", ci)
        yield meter("FT" + stem + "03", slot+2, ci, f"Supply {n}", f"Aanvoer {n}", "m³/h", 0, (2, 8, 40, 50))
        yield meter("TT" + stem + "04", slot+3, ci, f"Return {n}", f"Retour {n}", "°C", 70-2*n, (50, 60, 80, 90))
        yield meter("AT" + stem + "05", slot+4, ci, f"Conductivity {n}", f"Geleiding {n}", "mS/cm", 45, (1, 10, 70, 90))

    ut = "UT450100"
    yield add("PU450101", MOTOR, 0, "Ice water pump", "IJswaterpomp", ut)
    yield meter("TT450102", 1, ut, "Ice water supply", "IJswateraanvoer", "°C", 1.2, (0.1, 0.5, 3, 5))
    yield add("CV450201", MODULATING, 2, "Steam supply", "Stoomtoevoer", ut, SP=62, PV=62, Hand="true", ManualValue=62)
    yield meter("PT450202", 3, ut, "Steam pressure", "Stoomdruk", "bar", 6.1, (3, 4, 8, 9), 12)
    yield add("MO450301", MOTOR, 4, "Compressor", "Compressor", ut)
    yield meter("PT450302", 5, ut, "Air pressure", "Luchtdruk", "bar", 6.8, (4, 5, 8, 9), 12)

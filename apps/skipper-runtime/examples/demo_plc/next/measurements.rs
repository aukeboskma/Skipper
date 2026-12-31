//! Process measurements and controllers. The heating element follows the
//! controller and the diversion valve uses the measured holding temperature.

use super::{part, Plant, Plc, CIP, LINE, SEPARATOR, TANKS, UTILITY};

fn approach(p: &Plc, name: &str, field: &str, target: f64, dt: f64, tau: f64) -> f64 {
    let old = p.get(name, field);
    let value = old + (target - old) * (dt / tau).min(1.0);
    p.set(name, field, value);
    value
}

fn meter(p: &Plc, tag: &str, value: f64) -> f64 {
    let value = if p.on(tag, "Hand") {
        p.get(tag, "ManualValue")
    } else {
        p.set(tag, "ManualValue", value);
        value
    };
    let min = p.get(tag, "RangeMin");
    let max = p.get(tag, "RangeMax");
    let raw = (value - min) / (max - min).max(0.01) * 27648.0;
    p.set(tag, "Raw", raw.clamp(0.0, 27648.0));
    p.flag(tag, "OutOfRange", value < min || value > max);
    p.set(tag, "PV", value);
    value
}

fn controller(p: &Plc, name: &str, phase_sp: f64, actual: f64, active: bool) -> f64 {
    let sp = if p.on(name, "Remote") {
        phase_sp
    } else {
        p.get(name, "OperatorSP")
    };
    let cv = if p.on(name, "Hand") {
        p.get(name, "ManualValue")
    } else if active {
        (42.0 + (sp - actual) * p.get(name, "Gain")).clamp(0.0, 100.0)
    } else {
        0.0
    };
    let cv = cv
        .max(p.get(name, "MinOutput"))
        .min(p.get(name, "MaxOutput"));
    p.set(name, "SP", sp);
    p.set(name, "PhaseSP", phase_sp);
    p.set(name, "PV", actual);
    p.set(name, "CV", cv);
    p.flag(name, "Actief", active);
    cv
}

impl Plant {
    pub fn measurements(&mut self, p: &Plc, dt: f64) {
        let noise = (self.clock / 11.0).sin() * 0.04;
        for (attr, key, tag, drive) in [
            ("Temp", "Ice_SP", "TT450102", "PU450101"),
            ("SteamPressure", "Steam_SP", "PT450202", "CV450201"),
            ("AirPressure", "Air_SP", "PT450302", "MO450301"),
        ] {
            let on = p.on(drive, "Fwd_FB") || p.get(drive, "PV") > 0.0;
            let target = if on {
                p.get(UTILITY, key) + noise
            } else if attr == "Temp" {
                6.0
            } else {
                0.0
            };
            let value = approach(p, UTILITY, attr, target, dt, 15.0);
            meter(p, tag, value);
        }
        let temp = meter(p, "TT100030", 4.8 + noise);
        p.flag("TS100031", "Input", temp > 4.5);
        for tank in TANKS {
            let target = if p.on(&part("PV", tank, 9), "IsOpen") {
                p.get(tank, "Cool_SP") - 0.1
            } else if self.running(tank, "Fill") {
                4.8 + noise
            } else {
                p.get(tank, "Temp")
            };
            let value = approach(p, tank, "Temp", target, dt, 16.0);
            meter(p, &part("TT", tank, 11), value);
            meter(p, &part("LT", tank, 10), p.get(tank, "Level"));
            for (prefix, n, field) in [
                ("LSHH", 6, "HighHighLevel"),
                ("LSH", 7, "HighLevel"),
                ("LSL", 8, "LowLevel"),
            ] {
                p.flag(&part(prefix, tank, n), "Input", p.on(tank, field));
            }
        }
        let heat = p.on("PU150200", "Fwd_FB");
        let sp = if self.running(LINE, "Ster") {
            p.get(LINE, "Ster_SP")
        } else {
            p.get(LINE, "Prod_SP")
        };
        let measured = p.get("TT150160", "PV");
        let output = controller(p, "TIC150160", sp, measured, heat);
        p.set("CV150180", "SP", output);
        let target = if heat && p.get("CV150180", "PV") > 0.0 {
            p.get("TIC150160", "SP") + 0.25 + noise
        } else {
            22.0
        };
        let temp = approach(p, LINE, "Temp", target, dt, if heat { 9.0 } else { 360.0 });
        meter(p, "TT150160", temp);
        meter(p, "TT150150", temp * 0.74);
        p.set(LINE, "ReturnTemp", meter(p, "TT150170", 4.5 + noise));
        meter(p, "LT150110", p.get("TA150100", "Level"));
        meter(p, "PT150210", 3.2 + noise);
        p.set(LINE, "DeltaP", meter(p, "PDT150211", 0.6 + noise));
        p.set(LINE, "HoldTime", p.get(LINE, "Prod_Hold"));
        let fat = meter(
            p,
            "AT160110",
            p.get(SEPARATOR, "Separate_Fat") + noise * 0.2,
        );
        let cv = controller(
            p,
            "AIC160110",
            p.get(SEPARATOR, "Separate_Fat"),
            fat,
            self.running(SEPARATOR, "Separate"),
        );
        p.set("CV160111", "SP", cv);
        p.set(SEPARATOR, "Fat", fat);
        p.set(SEPARATOR, "Speed", p.get("MO160101", "Toerental"));
        p.set(
            SEPARATOR,
            "Temp",
            meter(p, "TT160120", p.get(SEPARATOR, "Separate_Temp") + noise),
        );
        let active = self.circuits.iter().any(Option::is_some);
        let target = p.get(CIP, "Prepare_Temp");
        let temp = approach(p, CIP, "Temp", target + noise, dt, 10.0);
        let cv = controller(p, "TIC400110", target, temp, active);
        p.set("CV400110", "SP", cv);
        p.flag(
            CIP,
            "Ready",
            temp >= target - 0.5 && p.get(CIP, "Conductivity") > 0.0,
        );
        p.set("MO160101", "SP", p.get(SEPARATOR, "Spin_Speed"));
        meter(p, "TT200030", 4.2 + noise);
        for unit in ["PL100001", "PL100002", "DL200100"] {
            p.set(unit, "Temp", 4.8 + noise);
        }
    }
}

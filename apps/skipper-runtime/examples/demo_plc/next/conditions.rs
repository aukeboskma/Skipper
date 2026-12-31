//! Condition numbers are supplied by the import, including per-object overrides.
//! The bit, summary and last cause all use the same evaluation.

use super::{Plant, Plc, CIP, CREAM, LINE, SEPARATOR, UTILITY};
use std::collections::BTreeMap;

pub(super) struct Condition {
    pub bit: String,
    pub number: u16,
    pub fault: bool,
}

pub(super) fn read(p: &Plc, name: &str) -> Vec<Condition> {
    let mut result = Vec::new();
    for prefix in ["IL", "RF"] {
        for i in 1..=16 {
            let bit = format!("{prefix}{i}");
            if p.addr(name, &bit).is_none() {
                break;
            }
            let number = p.get(name, &format!("{bit}_Text")) as u16;
            if number != 0 {
                result.push(Condition {
                    bit,
                    number,
                    fault: prefix == "RF",
                });
            }
        }
    }
    result
}

impl Plant {
    pub fn evaluate(&mut self, p: &Plc) {
        for (name, conditions) in &self.conditions {
            let mut il = Vec::new();
            let mut rf = Vec::new();
            let program = self.programs.get(name);
            let route = self.routes.iter().find(|r| r.name == *name);
            for condition in conditions {
                let code = condition.number;
                let active = if let Some(ph) = program {
                    self.blocked(p, ph, code)
                } else if let Some(r) = route {
                    self.route_blocked(p, r, code)
                } else {
                    false
                };
                let active = active
                    && (!condition.fault
                        || program.is_some_and(|ph| ph.active())
                        || route.is_some_and(|r| r.active()));
                p.flag(name, &condition.bit, active);
                if active {
                    if condition.fault {
                        rf.push(code);
                    } else {
                        il.push(code);
                    }
                }
            }
            if let Some(ph) = self.programs.get_mut(name) {
                ph.il = il;
                ph.rf = rf;
            } else if let Some(r) = self.routes.iter_mut().find(|r| r.name == *name) {
                r.il = il;
                r.rf = rf;
            }
        }
    }

    fn blocked(&self, p: &Plc, ph: &super::phase::Program, code: u16) -> bool {
        let unit = ph.unit.as_str();
        let phase = ph.key.as_str();
        let v = |attr: &str| p.get(unit, attr);
        let busy = |key: &str| self.active(unit, key);
        let failed = |tag: &str| p.on(tag, "Storing");
        let tank = unit.starts_with("TA");
        let raw = unit.starts_with("TA10");
        let part = |kind: &str, n: u8| super::part(kind, unit, n);
        let index = ph.index;
        let running = ph.active();
        let mut routes = self.routes.iter().filter(|r| r.selected);
        let circuit = self.circuit_for(unit, phase);
        let pump = if unit == "PL100002" {
            "PU100011"
        } else {
            "PU100010"
        };
        match code {
            101 => v("CleanStatus") != 3.0 && !running,
            102 => v("Level") >= v("Fill_MaxLevel"),
            103 => v("Volume") <= 0.0,
            104 => p.on(unit, "HighHighLevel"),
            105 => p.on(unit, "ManwayOpen"),
            106 => v("Quality") != 3.0,
            107 => v("RemainTimeCleaned") <= 0.0,
            108 => self.routes.iter().any(|r| {
                r.dest == unit
                    && r.selected
                    && v("Volume") > 0.0
                    && p.string(unit, "Product") != p.string(&r.source, "Product")
            }),
            109 => v("Level") < v("Agit_LowLevel"),
            110 => v("Volume") > 0.0,
            111 => ph.age > v("Cool_MaxTime") * 60.0 && v("Temp") > v("Cool_SP"),
            112 => p.on(unit, "AgeLimitActive"),
            201 => busy("Fill"),
            202 => busy("Empt"),
            203 => busy("CIP"),
            204 => busy("Maint"),
            205 => self
                .programs
                .values()
                .any(|other| other.unit == unit && other.key != phase && other.active()),
            301 if p.addr(unit, "Quality").is_none() => false,
            301 => {
                let second = self
                    .routes
                    .iter()
                    .any(|r| r.selected && r.dest == unit && r.source == "PL100002");
                failed(&part("PV", if second { 12 } else { 1 }))
            }
            302 => failed(&part("PV", 2)),
            303 => failed(if raw { "PU100050" } else { "PU200010" }),
            304 if raw => self
                .routes
                .iter()
                .any(|r| r.selected && r.dest == unit && failed(super::bay_pump(&r.source))),
            304 => failed(pump),
            305 | 306 => failed(&part("RW", 3)) || p.on(&part("RW", 3), "IsolatorOff"),
            307 => {
                let motor = part("RW", 3);
                ph.running()
                    && ph.run_time >= 5.0
                    && matches!(index, 1 | 2)
                    && p.get(&motor, "Toerental") < 1.0
            }
            308 => failed(&part("PV", 9)),
            309 if tank => failed(&part("TT", 11)),
            309 if unit == UTILITY => failed("TT450102"),
            309 => failed("TT150160"),
            310 => failed(&part("LT", 10)),
            312 if unit == "DL200100" => failed("FT200020"),
            312 => failed(if unit == "PL100002" {
                "FT100021"
            } else {
                "FT100020"
            }),
            315 => failed("PU150120"),
            316 => ph.forwarded && p.get("TT150160", "PV") < p.get("TIC150160", "SP"),
            317 => p.get("PDT150211", "PV") < v("Prod_DP"),
            318 => failed("PV150190"),
            319 => failed("MO160101"),
            320 => failed(if unit == LINE { "PU150200" } else { "CV400110" }),
            321 => failed("PU400201") || failed("PU400301"),
            322 => failed("AT400505") || failed("AT400605"),
            323 => {
                let minimum = p.get("MO160101", "MinSpeed");
                let ramp = p.get("MO160101", "RampTime");
                let spin_up = ramp * minimum / p.get("MO160101", "MaxSpeed").max(1.0);
                ph.running()
                    && index > 1
                    && ph.run_time > spin_up + 2.0
                    && p.get("MO160101", "Toerental") < minimum
            }
            324 => failed("AT160110"),
            325 => failed("PU450101"),
            326 => failed("CV450201"),
            327 => {
                let pressure = if phase == "Air" {
                    "AirPressure"
                } else {
                    "SteamPressure"
                };
                ph.running() && ph.run_time > 20.0 && v(pressure) < 3.0
            }
            328 => failed("MO450301"),
            401 if phase == "Deliver" => !routes.any(|r| r.dest == unit),
            401 if tank => self
                .routes
                .iter()
                .any(|r| r.selected && r.dest == unit && self.source_lost(p, r)),
            401 if unit == SEPARATOR => !self.active(LINE, "Prod"),
            401 => !routes.any(|r| r.dest == unit),
            402 if phase == "Unload" => {
                routes.any(|r| r.source == unit && self.destination_lost(p, r))
            }
            402 if tank => self
                .routes
                .iter()
                .any(|r| r.selected && r.source == unit && self.destination_lost(p, r)),
            402 if unit == SEPARATOR => p.get(CREAM, "Level") >= p.get(CREAM, "Fill_MaxLevel"),
            402 if unit == CIP => !self.circuits.iter().any(Option::is_some),
            402 => !routes.any(|r| r.source == unit),
            403 => ph.running() && ph.no_flow >= 10.0,
            404 => !p.on("PU450101", "Fwd_FB"),
            405 => p.get(UTILITY, "SteamPressure") < 3.0,
            406 => !p.on(unit, "Connected"),
            407 => p.get("TA400400", "Volume") <= 0.0,
            408 => p.get(UTILITY, "AirPressure") < 3.0,
            501 if unit == CIP => v(&format!("{phase}_Program")) == 0.0,
            501 => p.addr(unit, "CIP_Program").is_some() && v("CIP_Program") == 0.0,
            502 if phase == "CIP" => circuit.is_none() && self.circuits.iter().all(Option::is_some),
            502 if phase == "Dose" => self.circuits.iter().any(Option::is_some),
            502 => circuit.is_none(),
            503..=508 => self.cip_fault(p, circuit, code),
            601 => v("Quality") == 3.0,
            602 => running && v("Quality") == 4.0 && index == 5 && !ph.automatic,
            603 => running && index == 2 && ph.elapsed > Self::wait_time(p, unit) + 1.0,
            // The import contains no emergency stop input.
            _ => false,
        }
    }

    // A held peer or a valve still being sequenced is not a request for flow.
    // Count only consecutive missing feedback scans, once per PLC cycle.
    pub fn watch_flow(&mut self, p: &Plc, dt: f64) {
        let forwarding = self.forwarding_ready(p);
        let mut counters = Vec::new();
        for (name, ph) in &self.programs {
            if !ph.running() {
                continue;
            }
            let unit = ph.unit.as_str();
            let missing = match ph.key.as_str() {
                "Unload" | "Deliver" if ph.index == 2 => {
                    self.routes.iter().any(|r| {
                        if !r.running() {
                            return false;
                        }
                        if r.source == unit {
                            let fill = &self.programs[&format!("{}_Fill", r.dest)];
                            fill.running() && fill.index >= 2
                        } else if r.dest == unit {
                            self.programs[&format!("{}_Empt", r.source)].running()
                        } else {
                            false
                        }
                    }) && p.get(unit, "Flow") == 0.0
                }
                "Empt" if ph.index == 1 => {
                    self.routes.iter().any(|r| {
                        r.source == unit
                            && r.running()
                            && if r.dest == LINE {
                                forwarding
                            } else {
                                let delivery = &self.programs["DL200100_Deliver"];
                                delivery.running() && delivery.index == 2
                            }
                    }) && !p.on(&super::part("PV", unit, 2), "IsOpen")
                }
                "Prod" if ph.index == 4 => forwarding && p.get(unit, "Flow") == 0.0,
                "Separate" => {
                    self.routes
                        .iter()
                        .any(|r| r.source == SEPARATOR && r.running())
                        && self.running(CREAM, "Fill")
                        && !p.on("PU160130", "Fwd_FB")
                }
                "Ice" => !p.on("PU450101", "Fwd_FB"),
                "Water" | "Start" | "Ster" => !p.on("PU150120", "Fwd_FB"),
                "Flush" => !p.on("MO160101", "Fwd_FB"),
                _ => false,
            };
            counters.push((name.clone(), missing));
        }
        for (name, missing) in counters {
            if let Some(ph) = self.programs.get_mut(&name) {
                ph.no_flow = if missing { ph.no_flow + dt } else { 0.0 };
                ph.forwarded |= ph.key == "Prod" && p.get(LINE, "Flow") > 0.0;
            }
        }
    }
}

pub(super) fn catalog(
    p: &Plc,
    names: impl Iterator<Item = String>,
) -> BTreeMap<String, Vec<Condition>> {
    names.map(|name| (name.clone(), read(p, &name))).collect()
}

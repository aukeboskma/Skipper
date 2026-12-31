//! Timed transitions are in simulated seconds. Transportation steps wait for
//! the actual amount to move, rather than ending on an elapsed time alone.

use super::{Plant, Plc, CREAM, TANKS};

impl Plant {
    pub fn steps(&mut self, p: &Plc, dt: f64) {
        let mut completed = Vec::new();
        let mut advance = Vec::new();
        for (name, ph) in &self.programs {
            if !ph.running() {
                continue;
            }
            let unit = ph.unit.as_str();
            let elapsed = ph.elapsed;
            let index = ph.index;
            let setting = |attr: &str| p.get(unit, attr);
            let carrying = self
                .routes
                .iter()
                .any(|r| r.selected && (r.source == unit || r.dest == unit));
            let duration = match ph.key.as_str() {
                "Maint" | "QC" | "CIP" | "Circuit1" | "Circuit2" => continue,
                "Fill" if index == 0 => 2.0,
                "Fill" if index == 1 && carrying => {
                    if unit.starts_with("TA10") && unit != "TA100200" {
                        setting("Fill_DrainTime").max(1.0)
                    } else {
                        4.0
                    }
                }
                "Fill" if carrying => continue,
                "Fill" if index + 1 == ph.steps.len() => setting("Fill_DripTime").max(2.0),
                "Fill" => setting("Fill_FlushTime").max(2.0),
                "Empt" if index == 0 => 2.0,
                "Empt" if carrying => continue,
                "Empt" if unit == CREAM && self.volume[CREAM] > 0.0 => continue,
                "Empt" if index == 1 => setting("Empt_EmptyDelay").max(2.0),
                "Empt" if index == 2 => setting("Empt_Rinses") * setting("Empt_RinseTime"),
                "Empt" => 5.0,
                "Agit" if index == 0 => 1.0,
                "Agit" if index == 2 && self.running(unit, "QC") => continue,
                "Agit" if index == 3 => setting("Agit_OffTime") / 10.0,
                "Agit" => setting("Agit_OnTime") / 20.0,
                "Cool" if index == 0 => {
                    if setting("Temp") > setting("Cool_SP") {
                        continue;
                    }
                    1.0
                }
                "Cool" => 10.0,
                "Unload" | "Deliver" if index == 2 && carrying => continue,
                "Prod" if index == 2 => {
                    if p.get("TT150160", "PV") < p.get("TIC150160", "SP") {
                        continue;
                    }
                    setting("Prod_Hold")
                }
                "Prod" if index == 4 && carrying => continue,
                "Separate" if index == 1 && setting("Speed") < p.get("MO160101", "MinSpeed") => {
                    continue;
                }
                "Separate" if index == 2 && carrying => continue,
                "Ster" if index == 0 && setting("Temp") < setting("Ster_SP") => continue,
                "Ster" if index == 1 => setting("Ster_Time") * 2.0,
                "Prepare" if index == 1 && setting("Temp") < setting("Prepare_Temp") - 0.5 => {
                    continue;
                }
                "Flush" => setting("Flush_Time") / 3.0,
                "Ice" | "Steam" | "Air" if index + 1 == ph.steps.len() => continue,
                "Heat" if index == 1 && setting("Temp") < setting("Heat_SP") => continue,
                "Spin" if index == 1 && setting("Speed") < setting("Spin_Speed") => continue,
                _ => 5.0,
            };
            if elapsed >= duration {
                advance.push(name.clone());
            }
        }
        for name in advance {
            if let Some(ph) = self.programs.get_mut(&name) {
                ph.advance();
                if ph.finished {
                    completed.push((ph.unit.clone(), ph.key.clone()));
                }
            }
        }
        for (unit, phase) in completed {
            if phase == "Fill" && unit.starts_with("TA") {
                p.set(&unit, "StepNo", 20.0);
            }
        }
        for tank in TANKS {
            self.sample(p, tank);
            if self.running(tank, "Fill") && p.get(tank, "Agit_Auto") == 1.0 {
                self.start(tank, "Agit");
            }
            if self.running(tank, "Empt") {
                p.set(tank, "StepNo", 30.0);
            } else if !self.active(tank, "Fill") && !self.active(tank, "Empt") {
                p.set(tank, "StepNo", 20.0);
            }
        }
        if self.running(CREAM, "Empt")
            && p.get(CREAM, "Quality") == 3.0
            && p.on("PV160202", "IsOpen")
        {
            let removed = self.volume[CREAM].min(35.0 * dt);
            self.set_volume(p, CREAM, self.volume[CREAM] - removed);
            self.cream_out += removed;
        }
        for unit in ["TA400200", "TA400300", "TA400400", "TA150100"] {
            if self.running(unit, "Fill") {
                let v =
                    (p.get(unit, "Volume") + 30.0 * dt).min(p.get(unit, "Fill_MaxLevel") * 500.0);
                p.set(unit, "Volume", v);
                p.set(unit, "Level", v / 500.0);
                p.set(unit, "Weight", v);
            }
            if self.running(unit, "Empt") {
                let v = (p.get(unit, "Volume") - 30.0 * dt).max(0.0);
                p.set(unit, "Volume", v);
                p.set(unit, "Level", v / 500.0);
                p.set(unit, "Weight", v);
            }
            if self.running(unit, "Heat") {
                let target = p.get(unit, "Heat_SP");
                let temp = p.get(unit, "Temp");
                p.set(unit, "Temp", (temp + dt * 0.3).min(target));
            }
        }
        if self.clock % 60.0 < dt {
            for tank in TANKS {
                if self.volume[tank] > 0.0 {
                    let age = p.get(tank, "ActualProductTime") + 1.0;
                    p.set(tank, "ActualProductTime", age);
                    p.flag(tank, "AgeWarningActive", age >= p.get(tank, "AgeWarning"));
                    p.flag(tank, "AgeLimitActive", age >= p.get(tank, "AgeLimit"));
                }
            }
        }
        if self.clock % 3600.0 < dt {
            for tank in TANKS {
                let time = (p.get(tank, "RemainTimeCleaned") - 1.0).max(0.0);
                p.set(tank, "RemainTimeCleaned", time);
                if time == 0.0 && self.volume[tank] == 0.0 && !self.active(tank, "CIP") {
                    p.set(tank, "CleanStatus", 4.0);
                }
            }
        }
    }
}

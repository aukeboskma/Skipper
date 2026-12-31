//! Tanks wait in arrival order. A held wash keeps its circuit and destination.

use super::{part, Plant, Plc, CIP, CIRCUITS};
use crate::{COMPLETE, IDLE};

impl Plant {
    pub fn circuit_for(&self, unit: &str, phase: &str) -> Option<usize> {
        if unit == CIP {
            return CIRCUITS.iter().position(|key| *key == phase);
        }
        self.circuits
            .iter()
            .position(|target| target.as_deref() == Some(unit))
    }

    pub fn cip_fault(&self, p: &Plc, circuit: Option<usize>, code: u16) -> bool {
        let Some(i) = circuit else {
            return false;
        };
        let Some(target) = self.circuits[i].as_deref() else {
            return false;
        };
        let key = CIRCUITS[i];
        let phase = &self.programs[&format!("{CIP}_{key}")];
        let stem = 5 + i;
        let washing = matches!(phase.index, 2 | 4)
            && p.get(target, "CIP_Program") != 2.0
            && p.get(CIP, &format!("{key}_Program")) != 2.0
            && phase.elapsed > 15.0
            && self.circulation[i] > 15.0;
        match code {
            503 => {
                washing
                    && p.get(CIP, &format!("Return{}", i + 1)) < p.get(CIP, &format!("{key}_Temp"))
            }
            504 => washing && p.get(&format!("AT400{stem}05"), "PV") < p.get(CIP, "Recover_Min"),
            505 => {
                self.circulation[i] > 5.0
                    && phase.index > 0
                    && phase.index < 6
                    && p.get(CIP, &format!("Flow{}", i + 1))
                        < p.get(CIP, &format!("{key}_Flow")) * 0.8
            }
            506 => {
                p.on(&part("PV", target, 4), "Storing") || p.on(&part("PV", target, 5), "Storing")
            }
            507 => {
                p.on(&format!("PU400{stem}01"), "Storing")
                    || p.on(&format!("PU400{stem}02"), "Storing")
            }
            508 => !self.active(target, "CIP"),
            _ => false,
        }
    }

    pub fn assign_cip(&mut self, p: &Plc) {
        for ph in self.programs.values() {
            if ph.key == "CIP"
                && ph.active()
                && self.circuit_for(&ph.unit, "CIP").is_none()
                && !self.wash_queue.contains(&ph.unit)
            {
                self.wash_queue.push_back(ph.unit.clone());
            }
        }
        self.wash_queue.retain(|name| {
            self.programs
                .get(&format!("{name}_CIP"))
                .is_some_and(|ph| ph.active())
        });
        for (i, key) in CIRCUITS.iter().enumerate() {
            let code = format!("{CIP}_{key}");
            if let Some(target) = self.circuits[i].clone() {
                let name = format!("{target}_CIP");
                if !self.programs[&name].active() || !self.programs[&code].active() {
                    let clean = self.programs[&code].state == COMPLETE;
                    if clean {
                        p.set(&target, "CleanStatus", 3.0);
                        p.set(&target, "RemainTimeCleaned", 8.0);
                        if let Some(ph) = self.programs.get_mut(&name) {
                            ph.go(COMPLETE);
                        }
                    } else {
                        p.set(&target, "CleanStatus", 1.0);
                        if let Some(ph) = self.programs.get_mut(&code) {
                            ph.go(IDLE);
                        }
                    }
                    self.circuits[i] = None;
                    p.text(CIP, &format!("{key}_Target"), "");
                    p.flag(CIP, &format!("Selected{}", i + 1), false);
                }
            }
            if self.circuits[i].is_none()
                && self.programs[&code].state == IDLE
                && !self.programs[&code].stopped
                && p.get(CIP, &format!("{key}_Program")) > 0.0
            {
                if let Some(target) = self.wash_queue.pop_front() {
                    p.text(CIP, &format!("{key}_Target"), &target);
                    p.flag(CIP, &format!("Selected{}", i + 1), true);
                    p.set(&target, "CleanStatus", 2.0);
                    self.circuits[i] = Some(target);
                    if let Some(ph) = self.programs.get_mut(&code) {
                        ph.il.clear();
                        ph.start();
                    }
                }
            }
        }
    }

    pub fn wash(&mut self, p: &Plc, dt: f64) {
        for (i, key) in CIRCUITS.iter().enumerate() {
            let code = format!("{CIP}_{key}");
            let stem = i + 5;
            let name = format!("PU400{stem}01");
            let back = format!("PU400{stem}02");
            let mut flow = 0.0;
            let mut temp = 20.0;
            let mut conductivity = 0.0;
            let mut active = false;
            if let Some(target) = &self.circuits[i] {
                let tank = format!("{target}_CIP");
                active = self.running(target, "CIP") && self.running(CIP, key);
                if active && p.on(&name, "Fwd_FB") && p.on(&back, "Fwd_FB") {
                    flow = p.get(CIP, &format!("{key}_Flow"));
                    let step = self.programs[&code].index;
                    let wash = matches!(step, 2 | 4);
                    let rinse_only = p.get(target, "CIP_Program") == 2.0
                        || p.get(CIP, &format!("{key}_Program")) == 2.0;
                    if wash && !rinse_only {
                        temp = p.get(CIP, "Temp");
                        conductivity = p.get(CIP, "Conductivity");
                    }
                    let interval = if wash && !rinse_only {
                        p.get(CIP, &format!("{key}_Time")) * 2.0
                    } else if step == 6 {
                        p.get(target, "CIP_DripTime").max(5.0) / 3.0
                    } else {
                        12.0
                    };
                    if let Some(ph) = self.programs.get_mut(&code) {
                        if ph.elapsed >= interval {
                            ph.advance();
                        }
                    }
                    let step = self.programs[&code].index;
                    if let Some(ph) = self.programs.get_mut(&tank) {
                        ph.index = step.saturating_sub(1).min(ph.steps.len() - 1);
                    }
                }
            }
            self.circulation[i] = if active {
                self.circulation[i] + dt
            } else {
                0.0
            };
            let old = p.get(CIP, &format!("Return{}", i + 1));
            let reading = old + (temp - old) * (dt / 3.0).min(1.0);
            p.set(CIP, &format!("Return{}", i + 1), reading);
            p.set(CIP, &format!("Flow{}", i + 1), flow);
            p.set(&format!("FT400{stem}03"), "PV", flow);
            p.set(&format!("TT400{stem}04"), "PV", reading);
            p.set(&format!("AT400{stem}05"), "PV", conductivity);
        }
    }
}

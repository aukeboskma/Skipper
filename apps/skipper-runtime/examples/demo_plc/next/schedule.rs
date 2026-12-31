//! Automatic operation requests the same objects as an operator. A manual hold
//! remains in place. A stop inhibits automatic starts until the operator resets it.

use super::{Plant, Plc, CREAM, LINE, RAW, SEPARATOR, STORAGE, TANKS, UTILITY};
use crate::{COMPLETE, HELD, IDLE, RUNNING};

impl Plant {
    pub fn active(&self, unit: &str, phase: &str) -> bool {
        self.programs
            .get(&format!("{unit}_{phase}"))
            .is_some_and(|ph| ph.active())
    }

    pub fn running(&self, unit: &str, phase: &str) -> bool {
        self.programs
            .get(&format!("{unit}_{phase}"))
            .is_some_and(|ph| ph.running())
    }

    pub fn start(&mut self, unit: &str, key: &str) {
        if let Some(ph) = self.programs.get_mut(&format!("{unit}_{key}")) {
            ph.start();
        }
    }

    fn idle(&self, unit: &str, key: &str) -> bool {
        self.programs
            .get(&format!("{unit}_{key}"))
            .is_some_and(|ph| ph.state == IDLE && !ph.stopped)
    }

    fn requested(&self, name: &str) -> bool {
        self.routes
            .iter()
            .any(|r| r.ticket != 0 && (r.source == name || r.dest == name))
    }

    fn request(&mut self, source: &str, dest: &str) {
        if let Some(r) = self
            .routes
            .iter_mut()
            .find(|r| r.source == source && r.dest == dest)
        {
            r.request(&mut self.serial, false);
        }
    }

    pub fn auto(&mut self, p: &Plc) {
        for key in ["Air", "Steam", "Ice"] {
            self.start(UTILITY, key);
        }
        for tank in TANKS {
            if self.active(tank, "Maint") || self.active(tank, "CIP") {
                continue;
            }
            if self.volume[tank] <= 0.001 {
                if p.get(tank, "CleanStatus") != 3.0 && self.idle(tank, "Empt") {
                    self.start(tank, "CIP");
                }
            } else if p.get(tank, "Level") >= Self::batch_level(p, tank)
                && !self.requested(tank)
                && !self.active(tank, "Fill")
                && !self.active(tank, "Empt")
                && p.get(tank, "Quality") != 3.0
            {
                if p.get(tank, "Temp") > p.get(tank, "Cool_SP") + 0.1 {
                    self.start(tank, "Cool");
                }
                if !self.active(tank, "Cool") && self.idle(tank, "Fill") {
                    self.start(tank, "QC");
                }
            }
        }
        for bay in ["PL100001", "PL100002"] {
            if self.requested(bay) || !self.idle(bay, "Unload") {
                continue;
            }
            let offset = self.serial as usize % RAW.len();
            for tank in RAW.into_iter().cycle().skip(offset).take(RAW.len()) {
                if self.requested(tank)
                    || !self.idle(tank, "Fill")
                    || !self.idle(tank, "Empt")
                    || self.active(tank, "CIP")
                    || self.active(tank, "QC")
                    || self.active(tank, "Cool")
                    || p.get(tank, "CleanStatus") != 3.0
                    || p.get(tank, "Quality") == 3.0
                    || p.get(tank, "Level") >= Self::batch_level(p, tank)
                {
                    continue;
                }
                self.request(bay, tank);
                break;
            }
        }
        if !self.requested("DL200100") && self.idle("DL200100", "Deliver") {
            for tank in STORAGE {
                if self.idle(tank, "Empt")
                    && !self.requested(tank)
                    && self.volume[tank] > 0.001
                    && p.get(tank, "Quality") == 3.0
                {
                    self.request(tank, "DL200100");
                    break;
                }
            }
        }
        if !self.routes.iter().any(|r| r.dest == LINE && r.ticket != 0) {
            for tank in RAW {
                if !self.requested(tank)
                    && self.idle(tank, "Empt")
                    && self.volume[tank] > 0.001
                    && p.get(tank, "Quality") == 3.0
                {
                    self.request(tank, LINE);
                    break;
                }
            }
        }
        if self.routes.iter().any(|r| r.dest == LINE && r.ticket != 0)
            && !self
                .routes
                .iter()
                .any(|r| r.source == LINE && r.ticket != 0)
        {
            let mut candidates = STORAGE;
            candidates.sort_by(|a, b| self.volume[*b].total_cmp(&self.volume[*a]));
            for tank in candidates {
                if !self.requested(tank)
                    && self.idle(tank, "Fill")
                    && self.idle(tank, "Empt")
                    && p.get(tank, "CleanStatus") == 3.0
                    && p.get(tank, "Quality") != 3.0
                    && !self.active(tank, "QC")
                    && !self.active(tank, "Cool")
                    && p.get(tank, "Level") < Self::batch_level(p, tank)
                {
                    self.request(LINE, tank);
                    break;
                }
            }
        }
        if self
            .routes
            .iter()
            .any(|r| r.source == LINE && r.ticket != 0)
            && !self.requested(CREAM)
            && self.idle(CREAM, "Fill")
            && !self.active(CREAM, "QC")
            && !self.active(CREAM, "Cool")
            && p.get(CREAM, "Quality") != 3.0
            && p.get(CREAM, "CleanStatus") == 3.0
            && p.get(CREAM, "Level") < Self::batch_level(p, CREAM)
        {
            self.request(SEPARATOR, CREAM);
        }
        if self.idle(CREAM, "Empt") && p.get(CREAM, "Quality") == 3.0 {
            self.start(CREAM, "Empt");
        }
    }

    pub fn connect(&mut self, p: &Plc) {
        let mut requests = Vec::new();
        for r in &self.routes {
            if !r.selected || r.state == HELD {
                continue;
            }
            if r.source.starts_with("TA") {
                requests.push((r.source.clone(), "Empt"));
            } else if r.source.starts_with("PL") {
                requests.push((r.source.clone(), "Unload"));
            } else if r.source == SEPARATOR {
                requests.push((r.source.clone(), "Separate"));
            } else {
                requests.push((r.source.clone(), "Prod"));
            }
            if r.dest.starts_with("TA") {
                requests.push((r.dest.clone(), "Fill"));
            } else if r.dest == "DL200100" {
                requests.push((r.dest.clone(), "Deliver"));
            }
        }
        for (unit, phase) in requests {
            if !self.active(&unit, phase) {
                self.start(&unit, phase);
                if phase == "Fill" && self.running(&unit, phase) {
                    p.set(&unit, "Quality", 1.0);
                    p.set(&unit, "StepNo", 10.0);
                    p.set(&unit, "BatchID", p.get(&unit, "BatchID") + 1.0);
                }
            }
        }
        let mut started = Vec::new();
        for (i, r) in self.routes.iter().enumerate() {
            if !r.selected || r.state != IDLE || r.manual || !r.rf.is_empty() {
                continue;
            }
            let ready = if r.source.starts_with("PL") {
                self.running(&r.source, "Unload") && self.running(&r.dest, "Fill")
            } else if r.dest == LINE {
                self.running(&r.source, "Empt") && self.running(LINE, "Prod")
            } else if r.source == LINE {
                self.running(LINE, "Prod") && self.running(&r.dest, "Fill")
            } else if r.source == SEPARATOR {
                self.running(SEPARATOR, "Separate") && self.running(CREAM, "Fill")
            } else {
                self.running(&r.source, "Empt") && self.running(&r.dest, "Deliver")
            };
            if ready {
                started.push(i);
            }
        }
        for i in started {
            self.routes[i].state = RUNNING;
        }
    }

    pub fn complete_transports(&mut self, p: &Plc) {
        if !self.routes.iter().any(|r| r.dest == LINE && r.selected) {
            for ph in [format!("{LINE}_Prod"), format!("{SEPARATOR}_Separate")] {
                if let Some(program) = self.programs.get_mut(&ph) {
                    if program.running() && program.age > 10.0 {
                        program.go(COMPLETE);
                    }
                }
            }
            for r in &mut self.routes {
                if (r.source == LINE || r.source == SEPARATOR) && r.running() {
                    r.release(COMPLETE);
                }
            }
        }
        let mut ended = Vec::new();
        for r in &self.routes {
            if r.state == COMPLETE {
                if r.dest.starts_with("TA") {
                    ended.push((r.dest.clone(), "Fill"));
                }
                if r.source.starts_with("TA") {
                    ended.push((r.source.clone(), "Empt"));
                }
                if r.source.starts_with("PL") {
                    ended.push((r.source.clone(), "Unload"));
                }
                if r.dest == "DL200100" {
                    ended.push((r.dest.clone(), "Deliver"));
                }
            }
        }
        for (name, key) in ended {
            if let Some(ph) = self.programs.get_mut(&format!("{name}_{key}")) {
                if ph.running() {
                    let end = if key == "Empt" { 2 } else { ph.steps.len() - 1 };
                    ph.index = ph.index.max(end);
                    ph.elapsed = 0.0;
                }
            }
            if key == "Fill" {
                p.set(&name, "StepNo", 20.0);
            }
            if key == "Empt" && self.volume[&name] == 0.0 {
                if let Some(agit) = self.programs.get_mut(&format!("{name}_Agit")) {
                    if agit.automatic && agit.active() {
                        agit.go(COMPLETE);
                    }
                }
            }
        }
    }
}

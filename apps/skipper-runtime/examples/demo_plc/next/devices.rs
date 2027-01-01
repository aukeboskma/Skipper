//! Outputs follow the automatic request or the operator. Feedback has its
//! own delay, so an open command alone never moves milk.

use super::{part, Plant, Plc, CIP, CREAM, LINE, SEPARATOR, TANKS, UTILITY};
use skipper_model::Instance;
use std::collections::BTreeMap;

pub(super) struct Device {
    pub kind: String,
    pub delay: f64,
    pub hours: f64,
    pub failure: f64,
    pub owner: u16,
    pub wanted: bool,
}

pub(super) fn devices(instances: &[Instance]) -> BTreeMap<String, Device> {
    instances
        .iter()
        .filter(|i| {
            matches!(
                i.template.as_str(),
                "Demo_Valve"
                    | "Demo_Mixproof"
                    | "Demo_Motor"
                    | "Demo_Agitator"
                    | "Demo_Drive"
                    | "Demo_Measurement"
                    | "Demo_Flow"
                    | "Demo_Switch"
                    | "Demo_HandValve"
                    | "Demo_Counter"
                    | "Demo_ControlValve"
                    | "Demo_Controller"
            )
        })
        .map(|i| {
            (
                i.name.clone(),
                Device {
                    kind: i.template.clone(),
                    delay: 0.0,
                    hours: 0.0,
                    failure: 0.0,
                    owner: 1,
                    wanted: false,
                },
            )
        })
        .collect()
}

fn toggle(p: &Plc, name: &str, cmd: &str, state: &str) {
    if p.on(name, cmd) {
        p.flag(name, state, !p.on(name, state));
        p.flag(name, cmd, false);
    }
}

impl Device {
    pub fn inputs(&mut self, p: &Plc, name: &str, dt: f64) {
        toggle(p, name, "ManMode", "Hand");
        toggle(p, name, "SimMode", "Simulatie");
        toggle(p, name, "AlarmSupressMode", "Onderdrukt");
        let reset = p.on(name, "AlarmReset");
        if reset {
            self.failure = 0.0;
            p.flag(name, "AlarmReset", false);
            p.flag(name, "UnAck_Fault", false);
            p.flag(name, "Storing", false);
            p.flag(name, "OpenFault", false);
            p.flag(name, "Main_Fault", false);
            p.flag(name, "Fwd_Fault", false);
        }
        if self.failure > 0.0 {
            self.failure = (self.failure - dt).max(0.0);
            let fault = self.failure > 0.0;
            p.flag(name, "Storing", fault);
            p.flag(name, "UnAck_Fault", fault);
            p.flag(name, "OpenFault", fault);
            p.flag(name, "Main_Fault", fault);
            p.flag(name, "Fwd_Fault", fault);
        }
        if p.on(name, "Storing") {
            p.flag(name, "UnAck_Fault", true);
        }
        if self.kind == "Demo_Counter" {
            for (cmd, field) in [("BatchReset", "BatchTotal"), ("TotalReset", "Totaal")] {
                if p.on(name, cmd) {
                    p.set(name, field, 0.0);
                    p.flag(name, cmd, false);
                }
            }
        }
        self.owner = 1;
        self.wanted = false;
    }

    fn feedback(&mut self, p: &Plc, name: &str, dt: f64) {
        let valve = matches!(self.kind.as_str(), "Demo_Valve" | "Demo_Mixproof");
        let (output, manual, auto, feedback) = if valve {
            ("Open", "ManMain1", "Main1Auto", "IsOpen")
        } else {
            ("Draait", "ManRun", "RunAuto", "Fwd_FB")
        };
        let hand = p.on(name, "Hand");
        let failed = p.on(name, "Storing") || p.on(name, "IsolatorOff");
        let wanted = if hand {
            p.on(name, manual)
        } else {
            self.wanted
        };
        let on = wanted && !failed;
        p.flag(name, auto, self.wanted);
        if !hand {
            p.flag(name, manual, self.wanted);
        }
        if on != p.on(name, output) {
            let delay = match (valve, on) {
                (true, true) => "OpenDelay",
                (true, false) => "CloseDelay",
                (false, true) => "StartDelay",
                (false, false) => "StopDelay",
            };
            self.delay = p.get(name, delay);
            p.flag(name, output, on);
            if valve {
                p.flag(name, "IsOpen", false);
                p.flag(name, "IsDicht", false);
                p.set(name, "Cycles", p.get(name, "Cycles") + 1.0);
            } else if on {
                p.set(name, "Starts", p.get(name, "Starts") + 1.0);
            }
        }
        self.delay = (self.delay - dt).max(0.0);
        if self.delay == 0.0 || p.on(name, "Simulatie") || failed {
            p.flag(name, feedback, on);
            if valve {
                p.flag(name, "IsDicht", !on);
            }
        }
        if !valve && p.on(name, feedback) {
            self.hours += dt;
            if self.hours >= 3600.0 {
                p.set(name, "Hours", p.get(name, "Hours") + 1.0);
                self.hours -= 3600.0;
            }
        }
        if self.kind == "Demo_Mixproof" {
            for (cmd, seat) in [("ManMain2UppSeat", "UppSeat"), ("ManLowSeat", "LowSeat")] {
                let lift = hand && !on && !failed && p.on(name, cmd);
                if lift && !p.on(name, seat) {
                    let count = format!("{seat}_Cycles");
                    p.set(name, &count, p.get(name, &count) + 1.0);
                }
                p.flag(name, seat, lift);
                p.flag(name, &format!("{seat}_FB"), lift);
                if !hand || on {
                    p.flag(name, cmd, false);
                }
            }
        }
        if self.kind == "Demo_Drive" {
            let speed = if hand { "ManualSpeed" } else { "SP" };
            let rpm = if p.on(name, feedback) {
                p.get(name, speed)
                    .min(p.get(name, "MaxSpeed"))
                    .max(p.get(name, "MinSpeed"))
            } else {
                0.0
            };
            let current = p.get(name, "Toerental");
            let change = p.get(name, "MaxSpeed") * dt / p.get(name, "RampTime").max(0.1);
            let next = current + (rpm - current).clamp(-change, change);
            p.set(name, "Toerental", next);
            p.set(name, "Current", next / 200.0);
            p.set(name, "Power", next / 350.0);
            p.set(name, "FaultCode", if failed { 2.0 } else { 1.0 });
        }
    }

    fn update(&mut self, p: &Plc, name: &str, dt: f64) {
        let reserved = self.owner != 1 && !p.on(name, "Hand");
        p.flag(name, "Alloc", reserved);
        p.set(
            name,
            "Owner",
            f64::from(if reserved { self.owner } else { 1 }),
        );
        let locked = p.on(name, "IsolatorOff");
        p.flag(name, "IL", locked);
        p.set(name, "Reason", if locked { 313.0 } else { 0.0 });
        match self.kind.as_str() {
            "Demo_Valve" | "Demo_Mixproof" | "Demo_Motor" | "Demo_Agitator" | "Demo_Drive" => {
                self.feedback(p, name, dt);
            }
            "Demo_HandValve" => {
                p.flag(name, "ExpectedOpen", self.wanted);
                p.flag(name, "IsOpen", self.wanted);
                p.flag(name, "IsDicht", !self.wanted);
            }
            "Demo_ControlValve" => {
                let desired = p.get(name, "SP");
                let pos = if p.on(name, "Hand") {
                    p.get(name, "ManualValue")
                } else {
                    desired
                };
                p.set(name, "PV", pos);
                p.set(name, "Deviation", (pos - desired).abs());
            }
            "Demo_Switch" => {
                let signal = if p.on(name, "Hand") {
                    p.on(name, "ManualValue")
                } else {
                    p.on(name, "Input")
                } ^ p.on(name, "Invert");
                if signal != p.on(name, "Signaal") {
                    self.delay += dt;
                    let limit = if signal { "OnDelay" } else { "OffDelay" };
                    if self.delay >= p.get(name, limit) || p.on(name, "Simulatie") {
                        p.flag(name, "Signaal", signal);
                        p.set(name, "Edges", p.get(name, "Edges") + 1.0);
                        self.delay = 0.0;
                    }
                } else {
                    self.delay = 0.0;
                }
            }
            _ => {}
        }
    }
}

impl Plant {
    pub fn inputs(&mut self, p: &Plc, dt: f64) {
        for (name, device) in &mut self.devices {
            device.inputs(p, name, dt);
        }
        for (cmd, field) in [("BatchReset", "BatchTotal"), ("TotalReset", "Totaal")] {
            if !p.on("FQ200021", cmd) && p.get("FQ200021", field) == 0.0 {
                self.totals.insert(format!("FQ200021.{field}"), 0.0);
            }
        }
        if self.clock >= self.next_fault {
            let fault = self
                .routes
                .iter()
                .find(|r| r.running() && r.source.starts_with("PL"));
            let tag =
                fault.map(|r| part("PV", &r.dest, if r.source == "PL100002" { 12 } else { 1 }));
            if let Some(tag) = tag {
                self.fail(p, &tag);
                self.next_fault += 900.0;
            } else if self.running(LINE, "Prod") {
                self.fail(p, "PV150190");
                self.next_fault += 900.0;
            } else if self.running("DL200100", "Deliver") {
                self.fail(p, "PU200010");
                self.next_fault += 900.0;
            }
        }
    }

    pub fn fail(&mut self, p: &Plc, name: &str) {
        if let Some(d) = self.devices.get_mut(name) {
            d.failure = 90.0;
            p.flag(name, "Storing", true);
            p.flag(name, "UnAck_Fault", true);
            p.flag(name, "OpenFault", true);
            p.flag(name, "Main_Fault", true);
            p.flag(name, "Fwd_Fault", true);
            p.set(name, "FaultCount", p.get(name, "FaultCount") + 1.0);
        }
    }

    pub fn demand(&mut self, name: &str, owner: u16) {
        if let Some(device) = self.devices.get_mut(name) {
            device.wanted = true;
            device.owner = owner;
        }
    }

    pub fn outputs(&mut self, p: &Plc, dt: f64) {
        let mut requests = Vec::new();
        for r in &self.routes {
            if !r.running() {
                continue;
            }
            let source = &r.source;
            if (source.starts_with("TA") && !self.running(source, "Empt"))
                || (r.dest.starts_with("TA") && !self.running(&r.dest, "Fill"))
                || (source.starts_with("PL") && !self.running(source, "Unload"))
                || (r.dest == "DL200100" && !self.running(&r.dest, "Deliver"))
            {
                continue;
            }
            if source.starts_with("PL") {
                let second = source == "PL100002";
                let bay = if second { "PV100002" } else { "PV100001" };
                requests.push((bay.to_string(), 12));
                requests.push((super::bay_pump(source).to_string(), 12));
                requests.push((part("PV", &r.dest, if second { 12 } else { 1 }), 2));
                if !second {
                    requests.push(("PV100031".to_string(), 2));
                }
            } else if source.starts_with("TA") {
                requests.push((part("PV", source, 2), 3));
                if r.dest == LINE {
                    requests.push(("PU100050".to_string(), 3));
                    requests.push(("PV150220".to_string(), 17));
                } else {
                    requests.push(("PU200010".to_string(), 13));
                    requests.push(("HV200040".to_string(), 13));
                }
            } else {
                requests.push((part("PV", &r.dest, 1), 2));
                if source == SEPARATOR {
                    requests.push(("PU160130".to_string(), 19));
                    requests.push(("PV160121".to_string(), 19));
                }
            }
        }
        for (name, owner) in requests {
            self.demand(&name, owner);
        }
        if self.running(UTILITY, "Ice") {
            self.demand("PU450101", 26);
        }
        if self.running(UTILITY, "Air") {
            self.demand("MO450301", 28);
        }
        if self.active(LINE, "Prod")
            || self.running(LINE, "Start")
            || self.running(LINE, "Ster")
            || self.running(LINE, "Water")
        {
            self.demand("PU150120", 17);
            self.demand("PU150200", 17);
            if self.running(LINE, "Prod") && p.get("TT150160", "PV") >= p.get("TIC150160", "SP") {
                self.demand("PV150190", 17);
            }
        }
        if self.running(SEPARATOR, "Separate")
            || self.running(SEPARATOR, "Spin")
            || self.running(SEPARATOR, "Flush")
        {
            self.demand("MO160101", 19);
        }
        for (unit, pump) in [("TA400200", "PU400201"), ("TA400300", "PU400301")] {
            if self.running(unit, "Dose") || self.running(CIP, "Prepare") {
                self.demand(pump, 10);
            }
        }
        for tank in TANKS {
            if self.running(tank, "Cool") {
                self.demand(&part("PV", tank, 9), 5);
            }
            if self.running(tank, "Agit") {
                let key = format!("{tank}_Agit");
                let index = self.programs[&key].index;
                let motor = part("RW", tank, 3);
                if index != 3 {
                    self.demand(&motor, 4);
                }
                let low = p.get(tank, "Level") < p.get(tank, "Agit_HighLevel") || index == 1;
                p.flag(&motor, "Low", low);
            }
            if self.running(tank, "CIP") {
                self.demand(&part("PV", tank, 4), 6);
                self.demand(&part("PV", tank, 5), 6);
            }
        }
        if self.running(CREAM, "Empt") {
            self.demand("PV160202", 3);
        }
        for i in 0..2 {
            if self.circuits[i]
                .as_deref()
                .is_some_and(|target| self.running(target, "CIP"))
                && self.running(CIP, super::CIRCUITS[i])
            {
                let stem = 5 + i;
                self.demand(&format!("PU400{stem}01"), 22 + i as u16);
                self.demand(&format!("PU400{stem}02"), 22 + i as u16);
            }
        }
        self.follow_matrix();
        for (name, d) in &mut self.devices {
            d.update(p, name, dt);
        }
        for tank in TANKS {
            let motor = part("RW", tank, 3);
            let run = p.on(&motor, "Fwd_FB");
            let low = if p.on(&motor, "Hand") {
                p.on(&motor, "ManLow")
            } else {
                p.on(&motor, "Low")
            };
            p.flag(&motor, "LowSpeed_FB", run && low);
            p.flag(&motor, "HighSpeed_FB", run && !low);
            let speed = if low {
                "Agit_LowSpeed"
            } else {
                "Agit_HighSpeed"
            };
            p.set(
                &motor,
                "Toerental",
                if run { p.get(tank, speed) } else { 0.0 },
            );
        }
        p.flag(LINE, "Diverted", !p.on("PV150190", "IsOpen"));
    }
}

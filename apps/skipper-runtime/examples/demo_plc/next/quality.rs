//! A sample belongs to the current batch. A changed field is an operator
//! entry and takes precedence over the automatic result.

use super::{Plant, Plc, CREAM};
use crate::{COMPLETE, HELD};

const FIELDS: [&str; 4] = ["Fat", "Protein", "PH", "Temp"];

pub(super) struct Sample {
    values: [f64; 4],
    entered: [bool; 4],
}

fn readings(p: &Plc, tank: &str) -> [f64; 4] {
    FIELDS.map(|field| p.get(tank, &format!("Sample{field}")))
}

impl Plant {
    pub fn wait_time(p: &Plc, tank: &str) -> f64 {
        p.get(tank, "QC_WaitTime").max(1.0) * 2.0
    }

    pub fn sample(&mut self, p: &Plc, tank: &str) {
        let name = format!("{tank}_QC");
        let phase = &self.programs[&name];
        if !phase.active() {
            self.samples.remove(tank);
            return;
        }
        if phase.running() && phase.index == 0 {
            p.set(tank, "Quality", 2.0);
            if !self.active(tank, "Agit") {
                self.start(tank, "Agit");
            }
        }
        let phase = &self.programs[&name];
        let current = readings(p, tank);
        let sample = self.samples.entry(tank.to_string()).or_insert(Sample {
            values: current,
            entered: [false; 4],
        });
        for (i, value) in current.iter().enumerate() {
            sample.entered[i] |= *value != sample.values[i];
        }
        if phase.state == HELD {
            if p.get(tank, "Quality") == 4.0 && in_range(p, tank) {
                p.set(tank, "Quality", 2.0);
            }
            return;
        }
        let entered = sample.entered;
        let time = phase.elapsed;
        let step = phase.index;
        let mut next = false;
        match step {
            0 => {
                let agitator = super::part("RW", tank, 3);
                next = time >= p.get(tank, "QC_MixTime") / 10.0
                    && (p.on(&agitator, "Fwd_FB")
                        || p.get(tank, "Level") < p.get(tank, "Agit_LowLevel"));
            }
            1 => next = time >= 5.0,
            2 => {
                if time >= Self::wait_time(p, tank) || entered.iter().all(|v| *v) {
                    self.sample_count += 1;
                    let reject = self.sample_count % 8 == 0;
                    for (i, field) in FIELDS.iter().enumerate() {
                        if !entered[i] {
                            let value = match *field {
                                "Fat" if tank == CREAM => 40.0,
                                "Fat" => 3.6,
                                "Protein" if tank == CREAM => 2.2,
                                "Protein" => 3.4,
                                "PH" => 6.72,
                                _ if reject => 6.5,
                                _ => p.get(tank, "Temp"),
                            };
                            p.set(tank, &format!("Sample{field}"), value);
                        }
                    }
                    sample.values = readings(p, tank);
                    next = true;
                }
            }
            3 if time >= 3.0 => {
                let good = in_range(p, tank);
                p.set(tank, "Quality", if good { 3.0 } else { 4.0 });
                if let Some(ph) = self.programs.get_mut(&name) {
                    ph.index = if good { 4 } else { 5 };
                    ph.elapsed = 0.0;
                }
                if let Some(agit) = self.programs.get_mut(&format!("{tank}_Agit")) {
                    if agit.automatic && agit.running() {
                        agit.go(COMPLETE);
                    }
                }
            }
            4 if time >= 5.0 => {
                if let Some(ph) = self.programs.get_mut(&name) {
                    ph.go(COMPLETE);
                }
            }
            5 if time >= 5.0 => {
                if let Some(ph) = self.programs.get_mut(&name) {
                    if in_range(p, tank) {
                        p.set(tank, "Quality", 3.0);
                        ph.index = 4;
                        ph.elapsed = 0.0;
                    } else if ph.automatic && !entered.iter().any(|x| *x) {
                        ph.go(COMPLETE);
                    } else {
                        ph.automatic = false;
                        ph.go(HELD);
                        ph.fault_hold = false;
                    }
                }
            }
            _ => {}
        }
        if next {
            if let Some(ph) = self.programs.get_mut(&name) {
                ph.advance();
            }
        }
    }
}

fn in_range(p: &Plc, tank: &str) -> bool {
    FIELDS.iter().all(|field| {
        let value = p.get(tank, &format!("Sample{field}"));
        value >= p.get(tank, &format!("QC_{field}Min"))
            && value <= p.get(tank, &format!("QC_{field}Max"))
    })
}

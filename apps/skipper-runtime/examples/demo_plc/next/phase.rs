//! Phase states and step numbers. A step index is local to one program;
//! the value sent to the HMI is the number from that program's text list.

use super::Plc;
use crate::{ABORTED, COMPLETE, HELD, IDLE, RUNNING, STOPPED};
use skipper_model::{Instance, ResolvedTag};
use std::collections::BTreeMap;

pub(super) type Programs = BTreeMap<String, Program>;

pub(super) struct Program {
    pub unit: String,
    pub key: String,
    pub steps: Vec<u16>,
    pub index: usize,
    pub elapsed: f64,
    pub no_flow: f64,
    pub run_time: f64,
    pub forwarded: bool,
    pub age: f64,
    pub automatic: bool,
    pub stopped: bool,
    pub fault_hold: bool,
    pub finished: bool,
    pub state: i16,
    pub il: Vec<u16>,
    pub rf: Vec<u16>,
}

pub(super) fn programs(
    instances: &[Instance],
    tags: &[ResolvedTag],
    lists: &serde_json::Value,
) -> Result<Programs, String> {
    let mut result = Programs::new();
    for obj in instances {
        let Some(unit) = &obj.parent else {
            continue;
        };
        let Some((_, key)) = obj.name.split_once('_') else {
            continue;
        };
        if !obj.template.starts_with("Demo_Phase_")
            && !obj.template.starts_with("Demo_Service_")
            && obj.template != "Demo_Line_CIP"
        {
            continue;
        }
        let scope = tags
            .iter()
            .find(|t| t.instance == obj.name && t.attribute == "StepNo")
            .and_then(|t| t.text_list.as_deref())
            .unwrap_or(&obj.template);
        let mut steps = lists
            .as_array()
            .and_then(|l| l.iter().find(|row| row["name"] == scope))
            .and_then(|row| row["texts"].as_object())
            .ok_or_else(|| format!("missing step list {scope}"))?
            .keys()
            .map(|s| s.parse::<u16>().map_err(|e| e.to_string()))
            .collect::<Result<Vec<_>, _>>()?;
        steps.sort_unstable();
        if steps.is_empty() {
            return Err(format!("empty step list {scope}"));
        }
        result.insert(
            obj.name.clone(),
            Program {
                unit: unit.clone(),
                key: key.to_string(),
                steps,
                index: 0,
                elapsed: 0.0,
                no_flow: 0.0,
                run_time: 0.0,
                forwarded: false,
                age: 0.0,
                automatic: false,
                stopped: false,
                fault_hold: false,
                finished: false,
                state: IDLE,
                il: Vec::new(),
                rf: Vec::new(),
            },
        );
    }
    Ok(result)
}

pub(super) fn command(p: &Plc, name: &str, attr: &str) -> i32 {
    let v = p.get(name, attr) as i32;
    if v != 0 {
        p.set(name, attr, 0.0);
    }
    v & !0xffff
}

pub(super) fn transition(state: i16, cmd: i32, blocked: bool, fault: bool) -> i16 {
    match (state, cmd) {
        (IDLE, 65536) if !blocked && !fault => RUNNING,
        (COMPLETE | STOPPED | ABORTED, 131072) => IDLE,
        (RUNNING, 262144) => HELD,
        (HELD, 524288) if !fault => RUNNING,
        (RUNNING | HELD | STOPPED, 1048576) => ABORTED,
        (RUNNING | HELD, 2097152) if !fault => COMPLETE,
        (RUNNING | HELD, 4194304) => STOPPED,
        _ if state == RUNNING && fault => HELD,
        _ => state,
    }
}

impl Program {
    pub fn active(&self) -> bool {
        matches!(self.state, RUNNING | HELD)
    }

    pub fn running(&self) -> bool {
        self.state == RUNNING
    }

    pub fn go(&mut self, state: i16) {
        if self.state == state {
            return;
        }
        self.finished = state == COMPLETE;
        self.no_flow = 0.0;
        self.run_time = 0.0;
        if state == IDLE || self.state == IDLE {
            self.index = 0;
            self.forwarded = false;
            self.elapsed = 0.0;
            self.age = 0.0;
        }
        self.state = state;
    }

    pub fn start(&mut self) {
        if self.state == IDLE && !self.stopped && self.il.is_empty() && self.rf.is_empty() {
            self.automatic = true;
            self.go(RUNNING);
        }
    }

    pub fn scan(&mut self, p: &Plc, name: &str, dt: f64) {
        self.finished = false;
        let cmd = command(p, name, "C");
        let fault = !self.rf.is_empty();
        if cmd != 0 {
            self.fault_hold = false;
            let state = transition(self.state, cmd, !self.il.is_empty(), fault);
            if state == RUNNING && self.state == IDLE {
                self.automatic = false;
            }
            if state == STOPPED || state == ABORTED {
                self.stopped = true;
            }
            if cmd == 131072 {
                self.stopped = false;
            }
            self.go(state);
        } else if self.running() && fault {
            self.go(HELD);
            self.fault_hold = self.automatic;
        } else if self.fault_hold && !fault {
            self.go(RUNNING);
            self.fault_hold = false;
        } else if self.state == COMPLETE {
            self.go(IDLE);
        }
        if self.running() {
            self.elapsed += dt;
            self.run_time += dt;
            self.age += dt;
        }
    }

    pub fn advance(&mut self) {
        self.elapsed = 0.0;
        self.no_flow = 0.0;
        if self.index + 1 == self.steps.len() {
            self.go(COMPLETE);
        } else {
            self.index += 1;
        }
    }

    pub fn publish(&self, p: &Plc, name: &str) {
        let step = if self.active() || self.state == COMPLETE {
            self.steps[self.index]
        } else {
            0
        };
        p.set(name, "State", f64::from(self.state));
        p.set(name, "StepNo", f64::from(step));
        p.flag(name, "IL", !self.il.is_empty());
        p.flag(name, "RF", !self.rf.is_empty());
    }
}

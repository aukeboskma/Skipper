//! A ticket keeps its place until the route is released. Selection reserves
//! both endpoints, including during a hold. A second bay can use another tank.

use super::phase::{command, transition};
use super::Plc;
use crate::{ABORTED, ACQUIRE, COMPLETE, HELD, IDLE, RUNNING, STOPPED};
use skipper_model::Instance;

pub(super) struct Route {
    pub name: String,
    pub source: String,
    pub dest: String,
    pub state: i16,
    pub ticket: u64,
    pub selected: bool,
    pub amount: f64,
    pub manual: bool,
    pub stopped: bool,
    pub fault_hold: bool,
    pub il: Vec<u16>,
    pub rf: Vec<u16>,
}

pub(super) fn routes(instances: &[Instance]) -> Vec<Route> {
    instances
        .iter()
        .filter(|i| i.template == "Demo_Transfer")
        .filter_map(|i| {
            let (source, dest) = i.name.strip_suffix("_Xfer")?.split_once('_')?;
            Some(Route {
                name: i.name.clone(),
                source: source.to_string(),
                dest: dest.to_string(),
                state: IDLE,
                ticket: 0,
                selected: false,
                amount: 0.0,
                manual: false,
                stopped: false,
                fault_hold: false,
                il: Vec::new(),
                rf: Vec::new(),
            })
        })
        .collect()
}

impl Route {
    pub fn running(&self) -> bool {
        self.state == RUNNING
    }

    pub fn active(&self) -> bool {
        matches!(self.state, RUNNING | HELD)
    }

    pub fn shares(&self, other: &Self) -> bool {
        self.source == other.source || self.dest == other.dest
    }

    pub fn request(&mut self, serial: &mut u64, manual: bool) {
        if self.ticket == 0 && self.state == IDLE && !self.stopped {
            *serial += 1;
            self.ticket = *serial;
            self.amount = 0.0;
            self.manual = manual;
        }
    }

    pub fn release(&mut self, state: i16) {
        self.selected = false;
        self.ticket = 0;
        self.state = state;
        self.fault_hold = false;
    }

    pub fn scan(&mut self, p: &Plc, serial: &mut u64) {
        let cmd = command(p, &self.name, "Commando");
        if cmd == ACQUIRE && self.state == IDLE {
            if self.ticket != 0 {
                self.release(IDLE);
                self.stopped = true;
            } else {
                self.stopped = false;
                self.request(serial, true);
            }
        } else if cmd != 0 {
            self.fault_hold = false;
            let blocked = !self.selected || !self.il.is_empty();
            let state = transition(self.state, cmd, blocked, !self.rf.is_empty());
            if matches!(state, STOPPED | ABORTED | COMPLETE) {
                self.release(state);
                self.stopped = state != COMPLETE;
            } else {
                self.state = state;
                if cmd == 131072 {
                    self.stopped = false;
                }
            }
        } else if self.running() && !self.rf.is_empty() {
            self.state = HELD;
            self.fault_hold = !self.manual;
        } else if self.fault_hold && self.rf.is_empty() {
            self.state = RUNNING;
            self.fault_hold = false;
        } else if self.state == COMPLETE {
            self.state = IDLE;
        }
    }

    pub fn publish(&self, p: &Plc, place: usize) {
        let name = &self.name;
        p.set(name, "Status", f64::from(self.state));
        p.flag(name, "Gevraagd", self.ticket != 0 && !self.selected);
        p.flag(name, "Geselecteerd", self.selected);
        p.flag(name, "Actief", self.running());
        p.flag(name, "Held", self.state == HELD);
        p.flag(name, "Acquired", self.selected);
        p.set(name, "Volgorde", place as f64);
        p.set(name, "Hoeveelheid", self.amount);
        p.flag(name, "Interlock", !self.il.is_empty());
        p.flag(name, "RF", !self.rf.is_empty());
        p.flag(name, "Storing", !self.rf.is_empty());
        let batch = if self.selected {
            p.get(&self.source, "BatchID")
        } else {
            0.0
        };
        p.set(name, "Gealloceerd", batch);
    }
}

pub(super) fn select(routes: &mut [Route]) {
    let mut order: Vec<_> = (0..routes.len())
        .filter(|&i| routes[i].ticket > 0)
        .collect();
    order.sort_by_key(|&i| routes[i].ticket);
    for i in order {
        if routes[i].selected || !routes[i].il.is_empty() {
            continue;
        }
        let busy = routes.iter().any(|r| r.selected && r.shares(&routes[i]));
        if !busy {
            routes[i].selected = true;
        }
    }
}

pub(super) fn publish(routes: &[Route], p: &Plc) {
    for r in routes {
        let place = if r.ticket == 0 {
            0
        } else {
            1 + routes
                .iter()
                .filter(|other| other.ticket != 0 && other.ticket < r.ticket && other.shares(r))
                .count()
        };
        r.publish(p, place);
    }
}

//! Product balance. Volumes stay in double precision until published as S7 REALs.

use super::routes::Route;
use super::{part, Plant, Plc, CREAM, LINE, SEPARATOR, TANKS};
use crate::COMPLETE;
use std::collections::BTreeMap;

pub(super) fn capacity(p: &Plc, name: &str) -> f64 {
    let level = p.get(name, "Level");
    if level > 0.0 {
        p.get(name, "Volume") * 100.0 / level
    } else {
        50_000.0
    }
}

impl Plant {
    pub fn source_lost(&self, p: &Plc, r: &Route) -> bool {
        if r.source.starts_with("PL") {
            !p.on(&r.source, "Connected")
        } else if r.source.starts_with("TA") {
            p.get(&r.source, "Quality") != 3.0
        } else {
            false
        }
    }

    pub fn destination_lost(&self, p: &Plc, r: &Route) -> bool {
        p.on(&r.dest, "ManwayOpen")
            || self.active(&r.dest, "CIP")
            || self.active(&r.dest, "Maint")
            || (r.dest == "DL200100" && !p.on(&r.dest, "Connected"))
    }

    pub fn route_blocked(&self, p: &Plc, route: &Route, code: u16) -> bool {
        let source = &route.source;
        let dest = &route.dest;
        let valve = if source.starts_with("TA") {
            part("PV", source, 2)
        } else {
            part("PV", dest, if source == "PL100002" { 12 } else { 1 })
        };
        let pump = match source.as_str() {
            "PL100001" | "PL100002" => super::bay_pump(source),
            LINE => "PU150120",
            SEPARATOR => "PU160130",
            _ if dest == LINE => "PU100050",
            _ => "PU200010",
        };
        match code {
            106 => p.get(source, "Quality") != 3.0,
            401 | 409 => self.source_lost(p, route),
            402 | 410 => self.destination_lost(p, route),
            411 => p.get(dest, "Level") >= p.get(dest, "Fill_MaxLevel"),
            412 => self
                .routes
                .iter()
                .any(|other| other.name != route.name && other.selected && other.shares(route)),
            330 => p.on(&valve, "Storing"),
            329 => p.on(pump, "Storing"),
            403 => route.active() && !p.on(pump, "Fwd_FB") && p.on(pump, "Storing"),
            _ => false,
        }
    }

    pub fn set_volume(&mut self, p: &Plc, name: &str, volume: f64) {
        let capacity = self.capacity[name];
        // The separator splits each batch into two floating-point quantities.
        // Discard only sub-microlitre residue at the empty boundary.
        let value = if volume < 1e-9 { 0.0 } else { volume };
        let level = value * 100.0 / capacity;
        self.volume.insert(name.to_string(), value);
        p.set(name, "Level", level);
        p.set(name, "Volume", value);
        let density = if name == CREAM { 0.99 } else { 1.03 };
        p.set(name, "Weight", density * value);
        p.flag(name, "LowLevel", level <= 2.0);
        p.flag(name, "HighLevel", level >= 90.0);
        p.flag(name, "HighHighLevel", level >= 95.0);
        if value == 0.0 {
            p.set(name, "ActualProductTime", 0.0);
            p.set(name, "Quality", 1.0);
            p.flag(name, "AgeWarningActive", false);
            p.flag(name, "AgeLimitActive", false);
            p.set(name, "CleanStatus", 1.0);
        }
    }

    pub fn initialise_volumes(&mut self, p: &Plc) {
        for name in TANKS {
            self.set_volume(p, name, self.volume[name]);
        }
    }

    pub fn batch_level(p: &Plc, tank: &str) -> f64 {
        p.get(tank, "Fill_MaxLevel").min(80.0)
    }

    fn remaining(&self, p: &Plc, r: &Route) -> f64 {
        let target = p.get(&r.name, "Doel") - r.amount;
        let limit = if r.dest.starts_with("TA") {
            let level = if r.manual {
                p.get(&r.dest, "Fill_MaxLevel")
            } else {
                Self::batch_level(p, &r.dest)
            };
            self.capacity[&r.dest] * level / 100.0 - self.volume[&r.dest]
        } else {
            self.volume[&r.source]
        };
        target.min(limit).max(0.0)
    }

    pub fn flow(&mut self, p: &Plc, dt: f64) {
        let mut rates: BTreeMap<String, f64> = BTreeMap::new();
        let mut changes: BTreeMap<&str, f64> = BTreeMap::new();
        let mut amounts = vec![0.0; self.routes.len()];
        for (i, r) in self.routes.iter().enumerate() {
            if !r.running() {
                continue;
            }
            if r.source.starts_with("PL") {
                let inlet = part("PV", &r.dest, if r.source == "PL100002" { 12 } else { 1 });
                let bay = if r.source == "PL100002" {
                    "PV100002"
                } else {
                    "PV100001"
                };
                if p.on(&inlet, "IsOpen")
                    && p.on(bay, "IsOpen")
                    && p.on(super::bay_pump(&r.source), "Fwd_FB")
                    && self.running(&r.dest, "Fill")
                    && self.programs[&format!("{}_Fill", r.dest)].index >= 2
                    && self.running(&r.source, "Unload")
                    && self.programs[&format!("{}_Unload", r.source)].index == 2
                {
                    let rate = p.get(&r.source, "Unload_Flow") * 4.0;
                    amounts[i] = self.remaining(p, r).min(rate * dt / 3.6);
                }
            } else if r.dest == "DL200100"
                && self.running(&r.source, "Empt")
                && self.running(&r.dest, "Deliver")
                && self.programs["DL200100_Deliver"].index == 2
                && p.on(&part("PV", &r.source, 2), "IsOpen")
                && p.on("HV200040", "IsOpen")
                && p.on("PU200010", "Fwd_FB")
                && p.get(&r.source, "Quality") == 3.0
            {
                let rate = p.get("DL200100", "Deliver_Flow") * 7.0;
                amounts[i] = self.remaining(p, r).min(rate * dt / 3.6);
            }
        }
        self.pasteur_flow(p, dt, &mut amounts);
        for (i, r) in self.routes.iter().enumerate() {
            let litres = amounts[i];
            if litres <= 0.0 {
                continue;
            }
            if r.source.starts_with("TA") {
                *changes.entry(r.source.as_str()).or_insert(0.0) -= litres;
            }
            if r.dest.starts_with("TA") {
                *changes.entry(r.dest.as_str()).or_insert(0.0) += litres;
            }
            if r.source.starts_with("PL") {
                self.intake += litres;
                *rates.entry(r.source.clone()).or_insert(0.0) += litres * 3.6 / dt;
            } else if r.dest == "DL200100" {
                self.delivered += litres;
                *rates.entry(r.dest.clone()).or_insert(0.0) += litres * 3.6 / dt;
            } else if r.dest == LINE {
                *rates.entry(LINE.to_owned()).or_insert(0.0) += litres * 3.6 / dt;
            }
        }
        let changes: Vec<_> = changes
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect();
        for (tank, change) in changes {
            self.set_volume(p, &tank, self.volume[&tank] + change);
        }
        for (r, amount) in self.routes.iter_mut().zip(amounts) {
            r.amount += amount;
        }
        for (unit, meter) in [
            ("PL100001", "FT100020"),
            ("PL100002", "FT100021"),
            ("DL200100", "FT200020"),
            (LINE, "FT150130"),
        ] {
            let rate = rates.get(unit).copied().unwrap_or_default();
            p.set(unit, "Flow", rate);
            p.set(meter, "PV", rate);
            let amount = rate * dt / 3.6;
            if unit.starts_with("PL") {
                self.total(p, meter, "Totaal", amount / 1000.0);
            } else if unit == LINE {
                self.total(p, LINE, "Total", amount / 1000.0);
            } else {
                p.set("FQ200021", "Flow", rate);
                self.total(p, "FQ200021", "Totaal", amount);
                self.total(p, "FQ200021", "BatchTotal", amount);
            }
        }
    }

    pub fn forwarding_ready(&self, p: &Plc) -> bool {
        self.running(LINE, "Prod")
            && self.programs["WW150100_Prod"].index == 4
            && p.get("TT150160", "PV") >= p.get("TIC150160", "SP")
            && self
                .routes
                .iter()
                .any(|r| r.dest == LINE && r.running() && self.running(&r.source, "Empt"))
            && self.routes.iter().any(|r| {
                r.source == LINE
                    && r.running()
                    && self.running(&r.dest, "Fill")
                    && self.programs[&format!("{}_Fill", r.dest)].index >= 2
            })
            && self.routes.iter().any(|r| {
                r.source == SEPARATOR
                    && r.running()
                    && self.running(SEPARATOR, "Separate")
                    && self.running(CREAM, "Fill")
            })
    }

    fn pasteur_flow(&self, p: &Plc, dt: f64, amounts: &mut [f64]) {
        if !self.forwarding_ready(p) {
            return;
        }
        let Some((i, input)) = self
            .routes
            .iter()
            .enumerate()
            .find(|(_, r)| r.dest == LINE && r.running())
        else {
            return;
        };
        let Some((j, output)) = self
            .routes
            .iter()
            .enumerate()
            .find(|(_, r)| r.source == LINE && r.running())
        else {
            return;
        };
        if !p.on("PU100050", "Fwd_FB")
            || !p.on("PU150120", "Fwd_FB")
            || !p.on("PV150190", "IsOpen")
            || !p.on("PV150220", "IsOpen")
            || !p.on(&part("PV", &input.source, 2), "IsOpen")
            || !p.on(&part("PV", &output.dest, 1), "IsOpen")
            || p.get(&input.source, "Quality") != 3.0
        {
            return;
        }
        let rate = p.get(LINE, "Prod_Flow") * 10.0;
        let mut litres = (rate * dt / 3.6).min(self.remaining(p, input));
        let Some((k, r)) = self
            .routes
            .iter()
            .enumerate()
            .find(|(_, r)| r.source == SEPARATOR && r.running())
        else {
            return;
        };
        if !p.on("PU160130", "Fwd_FB")
            || !p.on("PV160121", "IsOpen")
            || !p.on("MO160101", "Fwd_FB")
            || !p.on("PV160201", "IsOpen")
        {
            return;
        }
        let fraction = (p.get("CV160111", "PV") / 1000.0).clamp(0.01, 0.08);
        litres = litres.min(self.remaining(p, r) / fraction);
        litres = litres.min(self.remaining(p, output) / (1.0 - fraction));
        amounts[k] = litres * fraction;
        amounts[j] = litres - amounts[k];
        amounts[i] = litres;
    }

    fn total(&mut self, p: &Plc, object: &str, field: &str, delta: f64) {
        let key = format!("{object}.{field}");
        let total = self
            .totals
            .entry(key)
            .or_insert_with(|| p.get(object, field));
        *total += delta;
        p.set(object, field, *total);
    }

    pub fn finish_routes(&mut self, p: &Plc) {
        let mut ended = Vec::new();
        for (i, r) in self.routes.iter().enumerate() {
            if r.running() && self.remaining(p, r) <= 0.001 {
                ended.push(i);
            }
        }
        for i in ended {
            let r = &mut self.routes[i];
            r.release(COMPLETE);
            if r.source.starts_with("TA") && self.volume[&r.source] <= 0.001 {
                p.set(&r.source, "CleanStatus", 1.0);
            }
        }
    }
}

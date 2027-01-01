//! The new plant uses a single image of the process across both S7 listeners.

use super::Plc;
use skipper_core::Value;
use skipper_model::{Instance, ResolvedTag};
use snap7_server::{DataStore, S7Server, ServerConfig};
use std::error::Error;
use std::net::SocketAddr;

mod activation;
mod cip;
mod conditions;
mod devices;
mod measurements;
mod phase;
mod process;
mod quality;
mod routes;
mod schedule;
mod steps;

use std::collections::{BTreeMap, VecDeque};

const RAW: [&str; 3] = ["TA100100", "TA100200", "TA100300"];
const STORAGE: [&str; 3] = ["TA200100", "TA200200", "TA200300"];
const CREAM: &str = "TA160200";
const TANKS: [&str; 7] = [
    RAW[0], RAW[1], RAW[2], STORAGE[0], STORAGE[1], STORAGE[2], CREAM,
];
const LINE: &str = "WW150100";
const SEPARATOR: &str = "SE160100";
const UTILITY: &str = "UT450100";
const CIP: &str = "CI400100";
const CIRCUITS: [&str; 2] = ["Circuit1", "Circuit2"];

fn part(kind: &str, unit: &str, number: u8) -> String {
    format!("{kind}{}{number:02}", &unit[2..6])
}

fn bay_pump(unit: &str) -> &'static str {
    if unit == "PL100002" {
        "PU100011"
    } else {
        "PU100010"
    }
}

impl Plc {
    fn on(&self, name: &str, field: &str) -> bool {
        self.get(name, field) != 0.0
    }

    fn string(&self, name: &str, field: &str) -> String {
        let Some(addr) = self.addr(name, field) else {
            return String::new();
        };
        let bytes = self.s.read_bytes(addr.db, addr.start, addr.byte_len());
        let n = usize::from(bytes[1]).min(bytes.len() - 2);
        String::from_utf8_lossy(&bytes[2..2 + n]).into_owned()
    }
}

struct Plant {
    programs: phase::Programs,
    conditions: BTreeMap<String, Vec<conditions::Condition>>,
    devices: BTreeMap<String, devices::Device>,
    matrix: activation::Matrix,
    routes: Vec<routes::Route>,
    serial: u64,
    clock: f64,
    next_fault: f64,
    circuits: [Option<String>; 2],
    circulation: [f64; 2],
    wash_queue: VecDeque<String>,
    capacity: BTreeMap<String, f64>,
    volume: BTreeMap<String, f64>,
    totals: BTreeMap<String, f64>,
    samples: BTreeMap<String, quality::Sample>,
    sample_count: u64,
    intake: f64,
    delivered: f64,
    cream_out: f64,
    auto: bool,
    areas: BTreeMap<String, String>,
}

impl Plant {
    fn new(
        p: &Plc,
        instances: &[Instance],
        tags: &[ResolvedTag],
        lists: &serde_json::Value,
    ) -> Result<Self, String> {
        let programs = phase::programs(instances, tags, lists)?;
        let routes = routes::routes(instances);
        let conditions = conditions::catalog(
            p,
            programs
                .keys()
                .cloned()
                .chain(routes.iter().map(|r| r.name.clone())),
        );
        let mut plant = Self {
            programs,
            conditions,
            devices: devices::devices(instances),
            matrix: activation::matrix(instances),
            routes,
            serial: 0,
            clock: 0.0,
            next_fault: 900.0,
            circuits: [None, None],
            circulation: [0.0; 2],
            wash_queue: VecDeque::new(),
            capacity: TANKS
                .iter()
                .map(|&t| (t.to_string(), process::capacity(p, t)))
                .collect(),
            volume: TANKS
                .iter()
                .map(|&t| (t.to_string(), p.get(t, "Volume")))
                .collect(),
            totals: BTreeMap::new(),
            samples: BTreeMap::new(),
            sample_count: 0,
            intake: 0.0,
            delivered: 0.0,
            cream_out: 0.0,
            auto: true,
            areas: instances
                .iter()
                .filter_map(|i| {
                    i.parent
                        .as_ref()
                        .map(|parent| (i.name.clone(), parent.clone()))
                })
                .collect(),
        };
        plant.initialise_volumes(p);
        Ok(plant)
    }

    fn tick(&mut self, p: &Plc, dt: f64) {
        self.clock += dt;
        self.inputs(p, dt);
        self.evaluate(p);
        for (name, ph) in &mut self.programs {
            ph.scan(p, name, dt);
        }
        for r in &mut self.routes {
            r.scan(p, &mut self.serial);
        }
        if self.auto {
            self.auto(p);
        }
        routes::select(&mut self.routes);
        self.evaluate(p);
        self.connect(p);
        self.assign_cip(p);
        self.outputs(p, dt);
        self.measurements(p, dt);
        self.flow(p, dt);
        self.watch_flow(p, dt);
        self.finish_routes(p);
        self.complete_transports(p);
        self.wash(p, dt);
        self.assign_cip(p);
        self.steps(p, dt);
        self.evaluate(p);
        for (name, ph) in &self.programs {
            ph.publish(p, name);
        }
        routes::publish(&self.routes, p);
        self.alarms(p);
    }

    fn alarms(&self, p: &Plc) {
        let mut count = BTreeMap::new();
        let mut priority = BTreeMap::new();
        let mut add = |name: &str, prio: u16| {
            let mut item = name;
            while let Some(parent) = self.areas.get(item) {
                *count.entry(parent.as_str()).or_insert(0_u32) += 1;
                let top = priority.entry(parent.as_str()).or_insert(prio);
                *top = (*top).min(prio);
                item = parent;
            }
        };
        for name in self.devices.keys() {
            if p.on(name, "Storing") && !p.on(name, "Onderdrukt") {
                add(name, 300);
            }
        }
        for (name, ph) in &self.programs {
            if !ph.rf.is_empty() {
                add(name, 300);
            }
        }
        for unit in [LINE, SEPARATOR, CIP, UTILITY] {
            let tripped = self
                .programs
                .values()
                .any(|ph| ph.unit == unit && ph.active() && !ph.rf.is_empty());
            p.flag(unit, "Trip", tripped);
            if tripped {
                add(unit, 300);
            }
        }
        for r in &self.routes {
            if !r.rf.is_empty() {
                add(&r.name, 300);
            }
        }
        for tank in TANKS {
            for (field, prio) in [
                ("ManwayOpen", 300),
                ("HighHighLevel", 100),
                ("AgeWarningActive", 600),
                ("AgeLimitActive", 300),
            ] {
                if p.on(tank, field) {
                    add(tank, prio);
                }
            }
            if p.get(tank, "Level") > 92.0 {
                add(tank, 500);
            }
        }
        for unit in self
            .areas
            .values()
            .collect::<std::collections::BTreeSet<_>>()
        {
            if p.addr(unit, "AlarmCount").is_none() {
                continue;
            }
            p.set(
                unit,
                "AlarmCount",
                f64::from(*count.get(unit.as_str()).unwrap_or(&0)),
            );
            p.set(
                unit,
                "HighestAlarm",
                f64::from(*priority.get(unit.as_str()).unwrap_or(&0)),
            );
            let running = self
                .programs
                .values()
                .any(|ph| ph.unit == *unit && ph.running());
            let held = self
                .programs
                .values()
                .any(|ph| ph.unit == *unit && ph.state == crate::HELD);
            p.flag(unit, "AnyPhaseRunning", running);
            p.flag(unit, "AnyPhaseHeld", held);
        }
    }
}

pub(super) fn memory(tags: &[ResolvedTag]) -> Plc {
    let mut objects = std::collections::HashMap::new();
    for tag in tags {
        if let Some(addr) = tag.address.as_ref().and_then(|a| a.s7()) {
            objects
                .entry(tag.instance.clone())
                .or_insert_with(std::collections::HashMap::new)
                .insert(tag.attribute.clone(), addr.clone());
        }
    }
    Plc {
        s: DataStore::new(),
        tags: objects,
    }
}

pub(super) fn initialise(p: &Plc, tags: &[ResolvedTag]) {
    for t in tags {
        if let Some(value) = &t.sim_start {
            if let Value::String(s) = value {
                p.text(&t.instance, &t.attribute, s);
            } else if let Some(n) = value.as_f64() {
                p.set(&t.instance, &t.attribute, n);
            }
        }
    }
}

pub(super) async fn serve(
    p: &Plc,
    bind: String,
    extra: impl Iterator<Item = String>,
) -> Result<SocketAddr, Box<dyn Error>> {
    let mut servers = Vec::new();
    for address in std::iter::once(bind).chain(extra) {
        let server = S7Server::bind(ServerConfig {
            bind_addr: address.parse()?,
            max_connections: 16,
        })
        .await?;
        println!("S7 listener on {}", server.local_addr()?);
        servers.push(server);
    }
    let first = servers[0].local_addr()?;
    for server in servers {
        tokio::spawn(server.serve(p.s.clone()));
    }
    Ok(first)
}

pub(super) async fn run(
    p: Plc,
    instances: &[Instance],
    tags: &[ResolvedTag],
    file: &str,
    bind: String,
    extra: impl Iterator<Item = String>,
) -> Result<(), Box<dyn Error>> {
    let path = std::path::Path::new(file).with_file_name("demo-displays.json");
    let display: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path)?)?;
    let mut plant = Plant::new(&p, instances, tags, &display["text_lists"])?;
    plant.tick(&p, 0.5);
    serve(&p, bind, extra).await?;
    let mut timer = tokio::time::interval(std::time::Duration::from_millis(500));
    timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        timer.tick().await;
        plant.tick(&p, 0.5);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use skipper_model::{Resolver, Template};

    fn demo() -> Result<(Plc, Plant), Box<dyn Error>> {
        let data: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../../deploy/examples/demo-plant/demo-plant.json"
        ))?;
        let display: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../../deploy/examples/demo-plant/demo-displays.json"
        ))?;
        let templates: Vec<Template> = serde_json::from_value(data["templates"].clone())?;
        let instances: Vec<Instance> = serde_json::from_value(data["instances"].clone())?;
        let tags = Resolver::new(&templates, &instances)?.all_tags()?;
        let p = memory(&tags);
        initialise(&p, &tags);
        let plant = Plant::new(&p, &instances, &tags, &display["text_lists"])?;
        Ok((p, plant))
    }

    fn load(json: &str) -> Result<(Plc, Vec<Instance>), Box<dyn Error>> {
        let data: serde_json::Value = serde_json::from_str(json)?;
        let templates: Vec<Template> = serde_json::from_value(data["templates"].clone())?;
        let instances: Vec<Instance> = serde_json::from_value(data["instances"].clone())?;
        let tags = Resolver::new(&templates, &instances)?.all_tags()?;
        let p = memory(&tags);
        initialise(&p, &tags);
        Ok((p, instances))
    }

    #[test]
    fn start_values_and_shared_memory() -> Result<(), Box<dyn Error>> {
        let (p, _) = load(include_str!(
            "../../../../../deploy/examples/demo-plant/demo-plant.json"
        ))?;
        assert_eq!(p.get("TA100200", "Fill_MaxLevel"), 85.0);
        assert_eq!(p.get("TA100100_Empt", "IL4_Text"), 106.0);
        let other = p.s.clone();
        let addr = p
            .addr("CI400100", "Circuit1_Target")
            .ok_or("missing target")?;
        p.text("CI400100", "Circuit1_Target", "TA100100");
        assert_eq!(other.read_bytes(addr.db, addr.start + 2, 8), b"TA100100");
        Ok(())
    }

    #[test]
    fn old_demo_still_starts() -> Result<(), Box<dyn Error>> {
        let (p, instances) = load(include_str!(
            "../../../../../deploy/examples/demo-plant-old/demo-plant.json"
        ))?;
        assert!(p.addr("PL100001", "Unload_State").is_none());
        let mut phases = Vec::new();
        let mut plant =
            crate::plant::start(&p, &instances, &mut phases).ok_or("old demo missing")?;
        assert_eq!(p.get("TA100100", "Level"), 35.0);
        assert_eq!(p.get("WW150100", "Prod_State"), f64::from(crate::RUNNING));
        plant.tick(&p, 0.5, 0.5);
        assert_eq!(p.get("PU100010", "Draait"), 1.0);
        Ok(())
    }

    fn diagnostic(p: &Plc, plant: &Plant) -> String {
        let mut report = String::new();
        for (name, ph) in &plant.programs {
            if ph.active() || (ph.key == "Prod" && !ph.il.is_empty()) {
                report.push_str(&format!(
                    "{name} state={} step={} il={:?} rf={:?}; ",
                    ph.state, ph.index, ph.il, ph.rf
                ));
            }
        }
        for r in &plant.routes {
            if r.ticket > 0 {
                report.push_str(&format!(
                    "{} state={} amount={} il={:?} rf={:?}; ",
                    r.name, r.state, r.amount, r.il, r.rf
                ));
            }
        }
        for tank in TANKS {
            report.push_str(&format!(
                "{tank}: volume={} quality={} sample={:?}; ",
                plant.volume[tank],
                p.get(tank, "Quality"),
                ["Fat", "Protein", "PH", "Temp"]
                    .map(|field| p.get(tank, &format!("Sample{field}")))
            ));
        }
        for tag in ["PV150220", "PV150190", "PU100050", "PU150120", "PU450101"] {
            report.push_str(&format!(
                "{tag}: open={} running={}; ",
                p.get(tag, "IsOpen"),
                p.get(tag, "Fwd_FB")
            ));
        }
        report
    }

    #[test]
    fn three_hours_at_plc_rate() -> Result<(), Box<dyn Error>> {
        let (p, mut plant) = demo()?;
        let mut holds = BTreeMap::new();
        let mut previous = BTreeMap::new();
        let mut simultaneous = 0;
        let mut stalled = 0;
        let mut peak = [0.0_f64; 7];
        let mut samples = [0; 7];
        for _ in 0..21_600 {
            let before = plant.intake + plant.delivered + plant.cream_out;
            let stock = plant.volume[RAW[0]] + plant.volume[RAW[1]] + plant.volume[RAW[2]];
            plant.tick(&p, 0.5);
            let after = plant.intake + plant.delivered + plant.cream_out;
            let raw = plant.volume[RAW[0]] + plant.volume[RAW[1]] + plant.volume[RAW[2]];
            stalled = if before == after && stock == raw {
                stalled + 1
            } else {
                0
            };
            assert!(
                stalled <= 600,
                "no product movement at {}: {}",
                plant.clock,
                diagnostic(&p, &plant)
            );
            if p.on("PL100001", "Flow") && p.on("PL100002", "Flow") {
                simultaneous += 1;
            }
            for (name, phase) in &plant.programs {
                let old = previous.insert(name.clone(), phase.state);
                if old == Some(crate::RUNNING) && phase.state == crate::HELD {
                    let count = holds.entry(name.clone()).or_insert(0);
                    *count += 1;
                    assert!(*count <= 12, "{name} oscillates at {}", plant.clock);
                }
                assert!(
                    !phase.rf.contains(&403) && !phase.rf.contains(&316),
                    "{name} at {}: {:?}",
                    plant.clock,
                    phase.rf
                );
            }
            for (i, tank) in TANKS.iter().enumerate() {
                peak[i] = peak[i].max(p.get(tank, "Level"));
                if plant.programs[&format!("{tank}_QC")].finished {
                    samples[i] += 1;
                    assert!(p.get(tank, "Level") >= 70.0, "early sample {tank}");
                }
            }
        }
        assert!(
            simultaneous >= 5400,
            "parallel time {} s, peaks {peak:?}, samples {samples:?}",
            simultaneous / 2
        );
        assert!(
            peak[..6].iter().all(|level| *level >= 70.0),
            "peaks {peak:?}, samples {samples:?}"
        );
        assert!(peak[6] > 45.0, "cream level {}", peak[6]);
        Ok(())
    }

    #[test]
    fn one_day() -> Result<(), Box<dyn Error>> {
        let (p, mut plant) = demo()?;
        let initial = plant.volume.values().sum::<f64>();
        let mut filled = [false; 7];
        let mut emptied = [false; 7];
        let mut washed = [false; 7];
        let mut parallel = false;
        let mut fault = false;
        // Resolve startup and the first delivery at one-second intervals.
        // The long run uses wider scans but still covers the full day.
        while plant.clock < 86_400.0 {
            let dt = if plant.clock < 300.0 { 1.0 } else { 5.0 };
            plant.tick(&p, dt);
            let stock = plant.volume.values().sum::<f64>();
            let difference = initial + plant.intake - plant.delivered - plant.cream_out - stock;
            assert!(
                difference.abs() < 0.001,
                "balance {difference} at {}",
                plant.clock
            );
            parallel |= p.get("PL100001", "Flow") > 0.0 && p.get("PL100002", "Flow") > 0.0;
            fault |= TANKS
                .iter()
                .any(|t| p.on(t, "AnyPhaseHeld") && p.on(t, "AlarmCount"));
            for (i, tank) in TANKS.iter().enumerate() {
                filled[i] |= plant.running(tank, "Fill");
                emptied[i] |= plant.volume[*tank] == 0.0;
                washed[i] |= plant.programs[&format!("{tank}_CIP")].finished;
            }
        }
        assert_eq!(plant.clock, 86_400.0);
        for (i, tank) in TANKS.iter().enumerate() {
            assert!(
                filled[i] && emptied[i] && washed[i],
                "{tank}: fill={} empty={} wash={} {}",
                filled[i],
                emptied[i],
                washed[i],
                diagnostic(&p, &plant)
            );
        }
        assert!(parallel && fault);
        assert!(plant.delivered > initial);
        assert!(plant.intake > initial);
        assert!(plant.cream_out > 0.0);
        Ok(())
    }

    #[test]
    fn intake_matrix() -> Result<(), Box<dyn Error>> {
        for bay in ["PL100001", "PL100002"] {
            for tank in RAW {
                let (p, mut plant) = demo()?;
                plant.auto = false;
                let name = format!("{bay}_{tank}_Xfer");
                let before = plant.volume[tank];
                p.set(&name, "Commando", f64::from(crate::ACQUIRE));
                plant.tick(&p, 0.5);
                assert!(p.on(&name, "Geselecteerd"), "{name}");
                p.set(&name, "Commando", 65536.0);
                for _ in 0..80 {
                    plant.tick(&p, 0.5);
                }
                assert!(plant.volume[tank] > before, "{name}");
                assert!((plant.volume[tank] - before - p.get(&name, "Hoeveelheid")).abs() < 0.01);
            }
        }
        Ok(())
    }

    #[test]
    fn rejection_and_resample() -> Result<(), Box<dyn Error>> {
        let (p, mut plant) = demo()?;
        plant.auto = false;
        plant.sample_count = 7;
        plant.start(RAW[0], "QC");
        for _ in 0..180 {
            plant.tick(&p, 1.0);
        }
        assert_eq!(p.get(RAW[0], "Quality"), 4.0);
        assert_eq!(plant.sample_count, 8);
        assert_eq!(p.get("TA100100_QC", "State"), f64::from(crate::IDLE));
        plant.start(RAW[0], "QC");
        plant.tick(&p, 1.0);
        p.set(RAW[0], "SampleFat", 4.2);
        for _ in 0..180 {
            plant.tick(&p, 1.0);
        }
        assert_eq!(p.get(RAW[0], "Quality"), 3.0, "{}", diagnostic(&p, &plant));
        assert!((p.get(RAW[0], "SampleFat") - 4.2).abs() < 0.001);
        Ok(())
    }

    #[test]
    fn empty_boundary_releases_the_tank_for_cleaning() -> Result<(), Box<dyn Error>> {
        let (p, mut plant) = demo()?;
        plant.set_volume(&p, RAW[1], 0.00000000016);
        assert_eq!(plant.volume[RAW[1]], 0.0);
        assert_eq!(p.get(RAW[1], "Quality"), 1.0);
        assert_eq!(p.get(RAW[1], "CleanStatus"), 1.0);
        plant.tick(&p, 1.0);
        assert!(plant.running(RAW[1], "CIP"));
        Ok(())
    }

    #[test]
    fn release_required() -> Result<(), Box<dyn Error>> {
        let (p, mut plant) = demo()?;
        plant.auto = false;
        p.set("TA100100_Empt", "C", 65536.0);
        plant.tick(&p, 0.5);
        assert!(p.on("TA100100_Empt", "IL4"));
        assert!(!plant.running("TA100100", "Empt"));
        Ok(())
    }

    #[test]
    fn queue_and_operator_hold() -> Result<(), Box<dyn Error>> {
        let (p, mut plant) = demo()?;
        plant.auto = false;
        let first = "PL100001_TA100100_Xfer";
        let second = "PL100002_TA100100_Xfer";
        for route in [first, second] {
            p.set(route, "Commando", f64::from(crate::ACQUIRE));
        }
        plant.tick(&p, 1.0);
        assert!(p.on(first, "Geselecteerd"));
        assert!(p.on(second, "Gevraagd"));
        assert_eq!(p.get(second, "Volgorde"), 2.0);
        p.set(first, "Commando", 65536.0);
        for _ in 0..40 {
            plant.tick(&p, 1.0);
        }
        let amount = p.get(first, "Hoeveelheid");
        assert!(amount > 0.0);
        p.set(first, "Commando", 262144.0);
        for _ in 0..20 {
            plant.tick(&p, 1.0);
        }
        assert_eq!(amount, p.get(first, "Hoeveelheid"));
        assert!(p.on(second, "Gevraagd"));
        p.set(first, "Commando", 524288.0);
        for _ in 0..10 {
            plant.tick(&p, 1.0);
        }
        assert!(p.get(first, "Hoeveelheid") > amount);
        Ok(())
    }

    #[test]
    fn operator_stop_requires_reset() -> Result<(), Box<dyn Error>> {
        let (p, mut plant) = demo()?;
        let fill = "TA100100_Fill";
        for _ in 0..50 {
            plant.tick(&p, 1.0);
        }
        let before = plant.volume[RAW[0]];
        p.set(fill, "C", 4194304.0);
        for _ in 0..20 {
            plant.tick(&p, 1.0);
        }
        assert_eq!(p.get(fill, "State"), f64::from(crate::STOPPED));
        assert_eq!(plant.volume[RAW[0]], before);
        p.set(fill, "C", 131072.0);
        for _ in 0..40 {
            plant.tick(&p, 1.0);
        }
        assert!(plant.volume[RAW[0]] > before);
        Ok(())
    }

    #[test]
    fn reset_and_restart() -> Result<(), Box<dyn Error>> {
        let (p, mut plant) = demo()?;
        let fill = "TA100100_Fill";
        for _ in 0..60 {
            plant.tick(&p, 1.0);
        }
        let step = p.get(fill, "StepNo");
        assert!(step > 0.0);
        plant.fail(&p, "PV100101");
        plant.tick(&p, 1.0);
        assert_eq!(p.get(fill, "State"), f64::from(crate::HELD));
        assert!(p.on(fill, "RF1"));
        assert!(p.on("TA100100", "AlarmCount"));
        p.set(fill, "C", 262144.0);
        p.flag("PV100101", "AlarmReset", true);
        plant.tick(&p, 1.0);
        p.set(fill, "C", 524288.0);
        plant.tick(&p, 1.0);
        assert_eq!(p.get(fill, "StepNo"), step);
        assert!(plant.running("TA100100", "Fill"));
        for _ in 0..800 {
            plant.tick(&p, 1.0);
            if plant.programs[fill].finished {
                return Ok(());
            }
        }
        Err("fill did not complete".into())
    }

    fn hold_then_restart(p: &Plc, plant: &mut Plant, name: &str) {
        let (command, state) = if name.ends_with("_Xfer") {
            ("Commando", "Status")
        } else {
            ("C", "State")
        };
        assert_eq!(p.get(name, state), f64::from(crate::RUNNING), "{name}");
        p.set(name, command, 262144.0);
        for _ in 0..60 {
            plant.tick(p, 0.5);
            assert_eq!(p.get(name, state), f64::from(crate::HELD), "{name}");
            for (key, phase) in &plant.programs {
                assert!(
                    !phase.rf.contains(&403) && !phase.rf.contains(&505),
                    "{name}: {key} {:?}",
                    phase.rf
                );
            }
        }
        p.set(name, command, 524288.0);
        plant.tick(p, 0.5);
        assert_eq!(p.get(name, state), f64::from(crate::RUNNING), "{name}");
    }

    #[test]
    fn restart_each_transport_at_plc_rate() -> Result<(), Box<dyn Error>> {
        for name in [
            "PL100001_Unload",
            "PL100002_Unload",
            "TA100100_Fill",
            "TA100200_Fill",
            "TA100300_Fill",
            "TA100200_Empt",
            "WW150100_Prod",
            "SE160100_Separate",
            "TA160200_Fill",
            "TA200200_Fill",
            "TA200100_Empt",
            "TA200200_Empt",
            "DL200100_Deliver",
            "PL100001_TA100100_Xfer",
            "PL100002_TA100300_Xfer",
            "TA100200_WW150100_Xfer",
            "WW150100_TA200200_Xfer",
            "SE160100_TA160200_Xfer",
            "TA200100_DL200100_Xfer",
            "TA200200_DL200100_Xfer",
        ] {
            let (p, mut plant) = demo()?;
            if name == "TA100200_Fill" {
                p.set(RAW[0], "Quality", 3.0);
                p.set(RAW[1], "Quality", 1.0);
            }
            if name.starts_with("TA200200_Empt") || name == "TA200200_DL200100_Xfer" {
                p.set("TA200100", "Quality", 1.0);
                p.set("TA200200", "Quality", 3.0);
            }
            for route in &plant.routes {
                p.set(&route.name, "Doel", 4000.0);
            }
            for _ in 0..120 {
                plant.tick(&p, 0.5);
            }
            let started: Vec<_> = plant
                .routes
                .iter()
                .filter(|r| r.running())
                .map(|r| r.name.clone())
                .collect();
            hold_then_restart(&p, &mut plant, name);
            let mut completed = std::collections::BTreeSet::new();
            for _ in 0..400 {
                plant.tick(&p, 0.5);
                for r in &plant.routes {
                    if r.state == crate::COMPLETE {
                        completed.insert(r.name.clone());
                    }
                }
                if started.iter().all(|route| completed.contains(route)) {
                    break;
                }
            }
            assert!(
                started.iter().all(|route| completed.contains(route)),
                "{name}: {completed:?} {}",
                diagnostic(&p, &plant)
            );
            assert!(
                !plant.programs.values().any(|ph| ph.state == crate::HELD),
                "{name}: {}",
                diagnostic(&p, &plant)
            );
        }
        Ok(())
    }

    #[test]
    fn restart_remaining_product_paths() -> Result<(), Box<dyn Error>> {
        for name in [
            "TA100100_Empt",
            "TA100300_Empt",
            "TA100100_WW150100_Xfer",
            "TA100300_WW150100_Xfer",
            "TA200100_Fill",
            "TA200300_Fill",
            "WW150100_TA200100_Xfer",
            "WW150100_TA200300_Xfer",
            "TA200300_Empt",
            "TA200300_DL200100_Xfer",
        ] {
            let (p, mut plant) = demo()?;
            if name.starts_with("TA10") {
                p.set(RAW[1], "Quality", 1.0);
                p.set(&name[..8], "Quality", 3.0);
            } else if name.contains("TA200300_Empt") || name.ends_with("DL200100_Xfer") {
                p.set(STORAGE[0], "Quality", 1.0);
                p.set(STORAGE[2], "Quality", 3.0);
                plant.set_volume(&p, STORAGE[2], 10000.0);
            } else {
                let tank = if name.contains(STORAGE[0]) {
                    STORAGE[0]
                } else {
                    STORAGE[2]
                };
                p.set(STORAGE[1], "Quality", 3.0);
                p.set(tank, "Quality", 1.0);
                plant.set_volume(&p, tank, 10000.0);
            }
            for route in &plant.routes {
                p.set(&route.name, "Doel", 4000.0);
            }
            for _ in 0..120 {
                plant.tick(&p, 0.5);
            }
            hold_then_restart(&p, &mut plant, name);
            let mut completed = false;
            for _ in 0..400 {
                plant.tick(&p, 0.5);
                if p.get(name, "Status") == f64::from(crate::COMPLETE)
                    || p.get(name, "State") == f64::from(crate::COMPLETE)
                {
                    completed = true;
                    break;
                }
            }
            assert!(completed, "{name}: {}", diagnostic(&p, &plant));
        }
        Ok(())
    }

    #[test]
    fn restart_each_bay_to_each_tank() -> Result<(), Box<dyn Error>> {
        for bay in ["PL100001", "PL100002"] {
            for tank in RAW {
                let (p, mut plant) = demo()?;
                plant.auto = false;
                let route = format!("{bay}_{tank}_Xfer");
                p.set(&route, "Doel", 2000.0);
                p.set(&route, "Commando", f64::from(crate::ACQUIRE));
                plant.tick(&p, 0.5);
                p.set(&route, "Commando", 65536.0);
                for _ in 0..80 {
                    plant.tick(&p, 0.5);
                }
                let before = p.get(&route, "Hoeveelheid");
                assert!(before > 0.0, "{route}");
                hold_then_restart(&p, &mut plant, &route);
                assert_eq!(p.get(&route, "Hoeveelheid"), before);
                for _ in 0..320 {
                    plant.tick(&p, 0.5);
                    if plant.programs.values().all(|ph| !ph.active()) {
                        break;
                    }
                }
                assert_eq!(p.get(&route, "Hoeveelheid"), 2000.0, "{route}");
                assert!(plant.programs.values().all(|ph| !ph.active()), "{route}");
            }
        }
        Ok(())
    }

    #[test]
    fn restart_cream_dispatch_and_utilities() -> Result<(), Box<dyn Error>> {
        let (p, mut plant) = demo()?;
        p.set(CREAM, "Quality", 3.0);
        plant.set_volume(&p, CREAM, 2500.0);
        for _ in 0..40 {
            plant.tick(&p, 0.5);
        }
        hold_then_restart(&p, &mut plant, "TA160200_Empt");
        for _ in 0..240 {
            plant.tick(&p, 0.5);
        }
        assert_eq!(plant.volume[CREAM], 0.0);
        for key in ["Air", "Steam", "Ice"] {
            hold_then_restart(&p, &mut plant, &format!("{UTILITY}_{key}"));
            for _ in 0..60 {
                plant.tick(&p, 0.5);
            }
            assert!(plant.running(UTILITY, key));
        }
        assert!(p.get(LINE, "Flow") > 0.0, "{}", diagnostic(&p, &plant));
        Ok(())
    }

    #[test]
    fn restart_tank_programs() -> Result<(), Box<dyn Error>> {
        for tank in TANKS {
            for key in ["Agit", "Cool", "QC", "CIP"] {
                let (p, mut plant) = demo()?;
                plant.auto = false;
                p.set(tank, "Quality", 1.0);
                p.set(tank, "Temp", 5.2);
                let volume = if key == "CIP" { 0.0 } else { 35000.0 };
                plant.set_volume(&p, tank, volume);
                let name = format!("{tank}_{key}");
                plant.start(tank, key);
                for _ in 0..20 {
                    plant.tick(&p, 0.5);
                }
                hold_then_restart(&p, &mut plant, &name);
                for _ in 0..400 {
                    plant.tick(&p, 0.5);
                    if plant.programs[&name].finished {
                        break;
                    }
                }
                assert!(plant.programs[&name].finished, "{name}");
            }
        }
        Ok(())
    }

    #[test]
    fn restart_each_side_of_a_wash() -> Result<(), Box<dyn Error>> {
        for name in ["TA200200_CIP", "CI400100_Circuit1", "CI400100_Circuit2"] {
            let (p, mut plant) = demo()?;
            let circuit = if name.ends_with('2') {
                plant.set_volume(&p, RAW[0], 0.0);
                "Circuit2_Target"
            } else {
                "Circuit1_Target"
            };
            plant.set_volume(&p, STORAGE[1], 0.0);
            for _ in 0..80 {
                plant.tick(&p, 0.5);
            }
            assert_eq!(p.string(CIP, circuit), STORAGE[1]);
            hold_then_restart(&p, &mut plant, name);
            for _ in 0..400 {
                plant.tick(&p, 0.5);
                if plant.programs["TA200200_CIP"].finished {
                    break;
                }
            }
            assert_eq!(p.get(STORAGE[1], "CleanStatus"), 3.0, "{name}");
            assert!(p.string(CIP, circuit).is_empty());
        }
        Ok(())
    }

    #[test]
    fn cold_start_and_bumpless_manual() -> Result<(), Box<dyn Error>> {
        let (p, mut plant) = demo()?;
        p.set(LINE, "Temp", 24.0);
        p.set("TT150160", "PV", 24.0);
        let mut heating = false;
        for _ in 0..300 {
            plant.tick(&p, 0.5);
            let prod = &plant.programs["WW150100_Prod"];
            assert!(!prod.rf.contains(&316) && !prod.rf.contains(&403));
            if prod.index == 2 && p.get("TT150160", "PV") < p.get("TIC150160", "SP") {
                heating = true;
                assert_eq!(p.get(LINE, "Flow"), 0.0);
            }
        }
        assert!(heating && p.get(LINE, "Flow") > 0.0);
        let before = p.get("TT150160", "PV");
        p.flag("TT150160", "ManMode", true);
        plant.tick(&p, 0.5);
        assert_eq!(p.get("TT150160", "PV"), before);
        assert!(p.get(LINE, "Flow") > 0.0);
        Ok(())
    }

    #[test]
    fn diversion() -> Result<(), Box<dyn Error>> {
        let (p, mut plant) = demo()?;
        for _ in 0..90 {
            plant.tick(&p, 1.0);
        }
        assert!(p.get(LINE, "Flow") > 0.0, "{}", diagnostic(&p, &plant));
        for tank in TANKS {
            assert_eq!(p.get(tank, "AlarmCount"), 0.0, "{tank}");
        }
        let before = plant.volume[STORAGE[1]] + plant.volume[STORAGE[2]];
        p.flag("TT150160", "Hand", true);
        p.set("TT150160", "ManualValue", 65.0);
        for _ in 0..20 {
            plant.tick(&p, 1.0);
        }
        assert!(p.on(LINE, "Diverted"));
        assert!(plant.programs["WW150100_Prod"].rf.contains(&316));
        assert_eq!(p.get(LINE, "Flow"), 0.0);
        assert_eq!(before, plant.volume[STORAGE[1]] + plant.volume[STORAGE[2]]);
        Ok(())
    }

    #[test]
    fn two_circuits_and_waiting_tank() -> Result<(), Box<dyn Error>> {
        let (p, mut plant) = demo()?;
        for tank in RAW {
            plant.set_volume(&p, tank, 0.0);
        }
        plant.tick(&p, 0.5);
        assert_eq!(p.string(CIP, "Circuit1_Target"), RAW[0]);
        assert_eq!(p.string(CIP, "Circuit2_Target"), RAW[1]);
        assert!(p.on("TA100300_CIP", "IL4"));
        for _ in 0..400 {
            plant.tick(&p, 1.0);
            if plant.circuit_for(RAW[2], "CIP").is_some() {
                assert_eq!(p.get(RAW[0], "CleanStatus"), 3.0);
                return Ok(());
            }
        }
        Err("third wash did not start".into())
    }

    /// What the matrix says is what the PLC does: on in every scan of the step, or sometimes.
    #[test]
    fn activation_matrix_is_what_happens() -> Result<(), Box<dyn Error>> {
        let data: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../../deploy/examples/demo-plant/demo-plant.json"
        ))?;
        let instances: Vec<Instance> = serde_json::from_value(data["instances"].clone())?;
        let (p, mut plant) = demo()?;
        let mut last = BTreeMap::new();
        // Per device of a program and step: how often on, and how often off.
        let mut seen: BTreeMap<(String, i32, String), [u32; 2]> = BTreeMap::new();
        for scan in 0..10_800 {
            // Washing is one of the few things that somebody has to start.
            if scan == 200 {
                for unit in [LINE, SEPARATOR] {
                    if let Some(ph) = plant.programs.get_mut(&format!("{unit}_CIP")) {
                        ph.start();
                    }
                }
            }
            let step = |plant: &Plant, name: &str| {
                let ph = &plant.programs[name];
                ph.running().then(|| i32::from(ph.steps[ph.index]))
            };
            for name in plant.programs.keys() {
                last.insert(name.clone(), step(&plant, name));
            }
            plant.tick(&p, 0.5);
            for i in &instances {
                let Some(rows) = i.activation.get("StepNo") else {
                    continue;
                };
                // The scan in which the step changes still has the outputs of the old one.
                let now = step(&plant, &i.name);
                let Some(n) = now.filter(|_| now == last[&i.name]) else {
                    continue;
                };
                // A route that waits or is held by a fault switches everything off.
                let unit = &plant.programs[&i.name].unit;
                let mut routes = plant.routes.iter();
                if routes
                    .any(|r| r.selected && !r.running() && (r.source == *unit || r.dest == *unit))
                {
                    continue;
                }
                for r in rows {
                    let on = plant.devices[&r.tag].wanted;
                    let k = (i.name.clone(), n, r.tag.clone());
                    seen.entry(k).or_default()[usize::from(!on)] += 1;
                }
            }
        }
        let mut wrong = Vec::new();
        for i in &instances {
            for r in i.activation.get("StepNo").into_iter().flatten() {
                for &n in &r.on {
                    let k = (i.name.clone(), n, r.tag.clone());
                    let [on, off] = seen.get(&k).copied().unwrap_or_default();
                    if off > 0 {
                        wrong.push(format!("{k:?} on {on}, off {off}"));
                    }
                }
            }
        }
        assert!(seen.len() > 200, "only {} seen", seen.len());
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
        // Nothing that the PLC switches on is missing.
        let missing: Vec<_> = (plant.devices.iter())
            .filter(|(n, d)| d.wanted && !plant.matrix.contains_key(*n))
            .map(|(n, _)| n)
            .collect();
        assert!(missing.is_empty(), "{missing:?}");
        Ok(())
    }
}

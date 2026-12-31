//! The new plant uses a single image of the process across both S7 listeners.

use super::Plc;
use skipper_core::Value;
use skipper_model::{Instance, ResolvedTag};
use snap7_server::{DataStore, S7Server, ServerConfig};
use std::error::Error;
use std::net::SocketAddr;

pub(super) fn memory(tags: &[ResolvedTag]) -> Plc {
    Plc {
        s: DataStore::new(),
        tags: tags
            .iter()
            .filter_map(|t| {
                let addr = t.address.as_ref()?.s7()?;
                Some(((t.instance.clone(), t.attribute.clone()), addr.clone()))
            })
            .collect(),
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
    _instances: &[Instance],
    _file: &str,
    bind: String,
    extra: impl Iterator<Item = String>,
) -> Result<(), Box<dyn Error>> {
    serve(&p, bind, extra).await?;
    std::future::pending().await
}

#[cfg(test)]
mod tests {
    use super::*;
    use skipper_model::{Resolver, Template};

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
            "../../../../../deploy/examples/demo-plant-next/demo-plant.json"
        ))?;
        assert_eq!(p.get("TA100200", "Fill_MaxLevel"), 85.0);
        assert_eq!(p.get("TA100100_Empt", "IL4_Text"), 106.0);
        let other = p.s.clone();
        let addr = p.addr("CI400100", "Circuit1_Target").ok_or("missing target")?;
        p.text("CI400100", "Circuit1_Target", "TA100100");
        assert_eq!(other.read_bytes(addr.db, addr.start + 2, 8), b"TA100100");
        Ok(())
    }

    #[test]
    fn old_demo_still_starts() -> Result<(), Box<dyn Error>> {
        let (p, instances) = load(include_str!(
            "../../../../../deploy/examples/demo-plant/demo-plant.json"
        ))?;
        assert!(p.addr("PL100001", "Unload_State").is_none());
        let mut phases = Vec::new();
        let mut plant = crate::plant::start(&p, &instances, &mut phases).ok_or("old demo missing")?;
        assert_eq!(p.get("TA100100", "Level"), 35.0);
        assert_eq!(p.get("WW150100", "Prod_State"), f64::from(crate::RUNNING));
        plant.tick(&p, 0.5, 0.5);
        assert_eq!(p.get("PU100010", "Fwd_FB"), 1.0);
        Ok(())
    }
}

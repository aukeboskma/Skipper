//! Deploying or undeploying selected objects, see [`skipper_model::partial`].

use crate::cache::Source;
use crate::{compare, json, ConfigError, ConfigStore, DeployPlan, Kind};
use serde::Serialize;
use serde_json::Value as Json;
use skipper_model::partial::{compose, Error, Refused, Selection, Taken};
use std::collections::BTreeMap;
use tracing::info;

/// What a partial deploy does, or did.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Partial {
    /// The deployment this was calculated from.
    pub base: Option<i64>,
    pub plan: DeployPlan,
    /// What was taken from the configuration, or stops.
    pub taken: Taken,
    pub removed: Taken,
    /// Every node that gets the deployment.
    pub nodes: Vec<String>,
}

impl ConfigStore {
    /// Deploy or undeploy only `selection`; everything else keeps running as it is. Goes to
    /// all nodes that share the PLCs with `node`, like [`ConfigStore::deploy`]. A changed
    /// assignment of PLCs to nodes does not go along: that moves whole PLCs.
    ///
    /// Without `go` only the plan is returned. `expected` is the plan the engineer agreed to:
    /// when it would be another one by now, nothing is deployed.
    pub async fn deploy_selected(
        &self,
        node: &str,
        selection: &Selection,
        user: &str,
        comment: Option<&str>,
        expected: Option<&Json>,
        go: bool,
    ) -> Result<Result<Partial, Refused>, ConfigError> {
        let all = self.nodes().await?;
        let shared = all.iter().any(|n| n.name == node);
        // They get every deployment together, but a node that was added later has none yet.
        let from = all
            .iter()
            .filter(|_| shared)
            .max_by_key(|n| (n.deployment, n.name == node))
            .map_or(node, |n| n.name.as_str());
        let mut nodes = vec![node.to_string()];
        if shared {
            nodes.extend(all.iter().map(|n| n.name.clone()).filter(|n| n != node));
        }
        let base = self.latest_deployment(from).await?;
        let configured = self.load(Source::Configured).await?;
        let running = self.load(Source::Deployment(base)).await?;
        let (new, old) = (configured.versions, running.versions);
        let (configured, running) = (configured.model, running.model);
        let composed = match compose(&running, &configured, selection) {
            Ok(c) => c,
            Err(Error::Refused(r)) => return Ok(Err(r)),
            Err(Error::Invalid(e)) => return Err(ConfigError::Invalid(e)),
        };
        let m = composed.model;
        self.cache.check(&m).map_err(ConfigError::Invalid)?;
        let wrong = |e| ConfigError::Invalid(vec![e]);
        let p = Partial {
            base,
            plan: compare(&running, &m).map_err(wrong)?,
            taken: composed.taken,
            removed: composed.removed,
            nodes,
        };
        if expected.is_some_and(|e| *e != json(&p)) {
            return Ok(Err(Refused::Changed));
        }
        if !go || (p.taken.is_empty() && p.removed.is_empty()) {
            return Ok(Ok(p));
        }

        let mut placement = match shared {
            true => self.deployed_placement(from).await?,
            false => None,
        };
        if let Some(chosen) = self.placement().await?.filter(|_| shared) {
            match &mut placement {
                // A PLC that was not running yet has no place there.
                Some(now) => {
                    for d in p.taken.devices.iter() {
                        let known = running.devices.iter().any(|r| r.name == *d);
                        let owner = chosen.owner(d);
                        if !known && owner != now.default_node {
                            now.devices.insert(d.clone(), owner.to_string());
                        }
                    }
                }
                None => placement = Some(chosen),
            }
        }

        let mut rows: BTreeMap<(&str, &str), &str> = BTreeMap::new();
        let names = (m.templates.iter().map(|t| (Kind::Template, &t.name)))
            .chain(m.instances.iter().map(|i| (Kind::Instance, &i.name)))
            .chain(m.devices.iter().map(|d| (Kind::Device, &d.name)));
        for (kind, name) in names {
            let taken = match kind {
                Kind::Template => p.taken.templates.contains(name),
                Kind::Instance => p.taken.instances.contains(name),
                Kind::Device => p.taken.devices.contains(name),
            };
            let from = if taken { &new } else { &old };
            let version = from
                .get(&(kind, name.clone()))
                .ok_or_else(|| ConfigError::Corrupt(format!("no version of `{name}`")))?;
            rows.insert((kind.as_str(), name), version);
        }
        let kinds: Vec<&str> = rows.keys().map(|k| k.0).collect();
        let names: Vec<&str> = rows.keys().map(|k| k.1).collect();
        let versions: Vec<&str> = rows.values().copied().collect();

        let mut targets = Vec::new();
        for n in &p.nodes {
            let plan = match n == from {
                true => p.plan.clone(),
                false => compare(&self.deployed(n).await?, &m).map_err(wrong)?,
            };
            targets.push((n, plan));
        }

        let mut c = self.client.lock().await;
        let tx = c.transaction().await?;
        // Two engineers at the same time: the second would undo the first.
        tx.batch_execute("LOCK TABLE deployment IN SHARE ROW EXCLUSIVE MODE")
            .await?;
        let latest: Option<i64> = tx
            .query_one("SELECT max(id) FROM deployment WHERE node = $1", &[&from])
            .await?
            .get(0);
        if latest != base {
            return Ok(Err(Refused::Changed));
        }
        for (node, plan) in &targets {
            let id: i64 = tx
                .query_one(
                    "INSERT INTO deployment (node, deployed_by, comment, plan) VALUES ($1, $2, $3, $4) RETURNING id",
                    &[node, &user, &comment, &json(plan)],
                )
                .await?
                .get(0);
            tx.execute(
                "INSERT INTO deployment_object (deployment_id, kind, name, version)
                 SELECT $1, * FROM unnest($2::text[], $3::text[], $4::text[])",
                &[&id, &kinds, &names, &versions],
            )
            .await?;
            if let Some(pl) = &placement {
                tx.execute(
                    "INSERT INTO deployment_placement (deployment_id, placement) VALUES ($1, $2)",
                    &[&id, &json(pl)],
                )
                .await?;
            }
            info!(node, id, steps = plan.steps.len(), op = ?selection.op, "deployed a selection");
        }
        tx.commit().await?;
        Ok(Ok(p))
    }
}

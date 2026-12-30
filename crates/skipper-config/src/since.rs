//! The model for a screen: everything once, and after that only what changed. A plant has
//! over ten thousand objects, and the development environment asks after every step.
//!
//! The answer carries a `mark`: the clock of the database just before reading. A next
//! question with that mark gets the objects saved since. [`OVERLAP_S`] before it counts too,
//! because a version gets the time at which its transaction began, not when it was visible.

use crate::{model_from_rows, ConfigError, ConfigStore, Model};
use serde::Serialize;
use skipper_model::Device;
use std::collections::BTreeMap;

const OVERLAP_S: f64 = 120.0;

/// Name -> version of what is deployed to a node, and the devices themselves.
#[derive(Debug, Default, Serialize)]
pub struct DeployedVersions {
    pub templates: BTreeMap<String, String>,
    pub instances: BTreeMap<String, String>,
    pub devices: Vec<Device>,
}

#[derive(Debug, Default, Serialize)]
pub struct Removed {
    pub templates: Vec<String>,
    pub instances: Vec<String>,
    pub devices: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct Since {
    /// The whole model, or only what is new or changed.
    pub model: Model,
    /// Only with a mark: what is gone. Absent = `model` is everything.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub removed: Option<Removed>,
    /// Absent when the asker already has this deployment.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deployed: Option<DeployedVersions>,
    /// 0 = nothing was ever deployed to the node.
    pub deployment: i64,
    pub mark: f64,
}

impl ConfigStore {
    /// The configured model and what runs on `node`. `have` is the mark and the deployment
    /// of an earlier answer.
    pub async fn model_since(
        &self,
        node: &str,
        have: Option<(f64, i64)>,
    ) -> Result<Since, ConfigError> {
        let c = self.client.lock().await;
        let r = c
            .query_one(
                "SELECT extract(epoch FROM clock_timestamp())::float8,
                        (SELECT coalesce(max(id), 0) FROM deployment WHERE node = $1)",
                &[&node],
            )
            .await?;
        let (mark, deployment): (f64, i64) = (r.get(0), r.get(1));
        let from = have.map(|(mark, _)| mark - OVERLAP_S);
        let rows = match from {
            None => {
                c.query(
                    "SELECT v.kind, v.definition::text FROM object_current c
                       JOIN object_version v USING (kind, name, version)
                      ORDER BY v.kind, v.name",
                    &[],
                )
                .await?
            }
            Some(from) => {
                c.query(
                    "SELECT v.kind, v.definition::text FROM object_current c
                       JOIN object_version v USING (kind, name, version)
                      WHERE v.created_at >= to_timestamp($1)
                      ORDER BY v.kind, v.name",
                    &[&from],
                )
                .await?
            }
        };
        let model = model_from_rows(rows.iter().map(|r| (r.get(0), r.get(1))))?;
        let removed = match from {
            None => None,
            Some(from) => {
                let rows = c
                    .query(
                        "SELECT DISTINCT kind, name FROM object_version v
                          WHERE deleted AND created_at >= to_timestamp($1)
                            AND NOT EXISTS (SELECT 1 FROM object_current c
                                             WHERE c.kind = v.kind AND c.name = v.name)",
                        &[&from],
                    )
                    .await?;
                let mut out = Removed::default();
                for r in &rows {
                    match r.get::<_, &str>(0) {
                        "template" => out.templates.push(r.get(1)),
                        "instance" => out.instances.push(r.get(1)),
                        _ => out.devices.push(r.get(1)),
                    }
                }
                Some(out)
            }
        };
        let deployed = if have.is_some_and(|(_, id)| id == deployment) {
            None
        } else {
            let rows = c
                .query(
                    "SELECT d.kind, d.name, d.version, v.definition::text
                       FROM deployment_object d
                       LEFT JOIN object_version v ON d.kind = 'device' AND v.kind = d.kind
                        AND v.name = d.name AND v.version = d.version
                      WHERE d.deployment_id = $1 ORDER BY d.kind, d.name",
                    &[&deployment],
                )
                .await?;
            let mut out = DeployedVersions::default();
            for r in &rows {
                match (r.get::<_, &str>(0), r.get::<_, Option<&str>>(3)) {
                    ("template", _) => {
                        out.templates.insert(r.get(1), r.get(2));
                    }
                    ("instance", _) => {
                        out.instances.insert(r.get(1), r.get(2));
                    }
                    (_, Some(d)) => out.devices.push(
                        serde_json::from_str(d).map_err(|e| ConfigError::Corrupt(e.to_string()))?,
                    ),
                    _ => {}
                }
            }
            Some(out)
        };
        Ok(Since {
            model,
            removed,
            deployed,
            deployment,
            mark,
        })
    }
}

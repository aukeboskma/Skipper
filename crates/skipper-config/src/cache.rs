//! Keeps the configured objects in memory, so that reading a plant again costs little.
//!
//! The database stays in charge: every read asks it which version of every object counts,
//! and only the definitions that are not here yet are fetched and parsed. A row of
//! `object_version` is recognised by its transaction id and time as well, so a definition
//! that a migration rewrote, or a restored database, is read again.

use crate::{json, parse_version, Saved};
use crate::{ConfigError, ConfigStore, Kind, Model};
use semver::Version;
use skipper_model::check::check;
use skipper_model::resolve::ModelError;
use skipper_model::{Device, Instance, Template};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use tokio_postgres::{Client, Transaction};

/// Rows per statement when writing.
const BLOCK: usize = 2000;

#[derive(Clone)]
enum Object {
    Template(Arc<Template>),
    Instance(Arc<Instance>),
    Device(Arc<Device>),
}

type Name = (Kind, String);

/// Version, transaction id and time of a row.
type Row = (String, String, i64);

struct Entry {
    row: Row,
    object: Object,
}

/// A row that counts, with its definition once that is known.
struct Found {
    name: Name,
    row: Row,
    object: Option<Object>,
}

#[derive(Default)]
pub(crate) struct Cache {
    objects: Mutex<HashMap<Name, Entry>>,
    /// The last model that this process found right, see [`skipper_model::check`].
    right: Mutex<Option<Arc<Model>>>,
}

/// A model with the version of every object, devices included.
pub(crate) struct Loaded {
    pub model: Model,
    pub versions: HashMap<Name, String>,
}

pub(crate) enum Source {
    Configured,
    Deployment(Option<i64>),
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Cache {
    /// Everything that is wrong with `model`; only looks at what differs from the last one
    /// that was right.
    pub fn check(&self, model: &Model) -> Result<(), Vec<ModelError>> {
        let known = lock(&self.right).clone();
        check(model, known.as_deref())
    }

    /// `model` passed [`Cache::check`]. Versions may differ since: those cannot be wrong.
    pub fn is_right(&self, model: Model) {
        *lock(&self.right) = Some(Arc::new(model));
    }
}

fn parse(kind: Kind, definition: &str) -> Result<Object, ConfigError> {
    let bad = |e: serde_json::Error| ConfigError::Corrupt(e.to_string());
    Ok(match kind {
        Kind::Template => {
            Object::Template(Arc::new(serde_json::from_str(definition).map_err(bad)?))
        }
        Kind::Instance => {
            Object::Instance(Arc::new(serde_json::from_str(definition).map_err(bad)?))
        }
        Kind::Device => Object::Device(Arc::new(serde_json::from_str(definition).map_err(bad)?)),
    })
}

impl ConfigStore {
    pub(crate) async fn load(&self, source: Source) -> Result<Loaded, ConfigError> {
        let c = self.client.lock().await;
        const COLUMNS: &str = "v.kind, v.name, v.version, v.xmin::text,
            (extract(epoch FROM v.created_at) * 1000000)::int8";
        let rows = match &source {
            Source::Configured => {
                c.query(
                    &format!(
                        "SELECT {COLUMNS} FROM object_current c
                           JOIN object_version v USING (kind, name, version)
                          ORDER BY v.kind, v.name"
                    ),
                    &[],
                )
                .await?
            }
            Source::Deployment(id) => {
                c.query(
                    &format!(
                        "SELECT {COLUMNS} FROM deployment_object d
                           JOIN object_version v USING (kind, name, version)
                          WHERE d.deployment_id = $1 ORDER BY v.kind, v.name"
                    ),
                    &[id],
                )
                .await?
            }
        };
        let mut found: Vec<Found> = {
            let have = lock(&self.cache.objects);
            rows.iter()
                .map(|r| {
                    let name = (Kind::parse(r.get(0)), r.get::<_, String>(1));
                    let row = (r.get(2), r.get(3), r.get(4));
                    let object = have
                        .get(&name)
                        .filter(|e| e.row == row)
                        .map(|e| e.object.clone());
                    Found { name, row, object }
                })
                .collect()
        };
        self.fetch(&c, &mut found).await?;
        drop(c);

        let mut out = Loaded {
            model: Model::default(),
            versions: HashMap::with_capacity(found.len()),
        };
        let mut entries = HashMap::with_capacity(found.len());
        for Found { name, row, object } in found {
            let Some(object) = object else {
                return Err(ConfigError::Corrupt(format!(
                    "no definition of `{}`",
                    name.1
                )));
            };
            match &object {
                Object::Template(t) => out.model.templates.push(Template::clone(t)),
                Object::Instance(i) => out.model.instances.push(Instance::clone(i)),
                Object::Device(d) => out.model.devices.push(Device::clone(d)),
            }
            out.versions.insert(name.clone(), row.0.clone());
            entries.insert(name, Entry { row, object });
        }
        // Only what is configured: that is what gets read time and again, and what runs is
        // mostly the same.
        if matches!(source, Source::Configured) {
            *lock(&self.cache.objects) = entries;
        }
        Ok(out)
    }

    /// Fill in the objects that are missing.
    async fn fetch(&self, c: &Client, found: &mut [Found]) -> Result<(), ConfigError> {
        let missing: Vec<usize> = (0..found.len())
            .filter(|i| found[*i].object.is_none())
            .collect();
        for block in missing.chunks(BLOCK) {
            let at: Vec<i32> = block.iter().map(|i| *i as i32).collect();
            let kinds: Vec<&str> = block.iter().map(|i| found[*i].name.0.as_str()).collect();
            let names: Vec<&str> = block.iter().map(|i| found[*i].name.1.as_str()).collect();
            let versions: Vec<&str> = block.iter().map(|i| found[*i].row.0.as_str()).collect();
            let rows = c
                .query(
                    "SELECT u.at, v.definition::text
                       FROM unnest($1::int4[], $2::text[], $3::text[], $4::text[])
                              AS u (at, kind, name, version)
                       JOIN object_version v USING (kind, name, version)",
                    &[&at, &kinds, &names, &versions],
                )
                .await?;
            for r in &rows {
                let i = r.get::<_, i32>(0) as usize;
                found[i].object = Some(parse(found[i].name.0, r.get(1))?);
            }
        }
        Ok(())
    }

    pub(crate) async fn load_deployed(&self, node: &str) -> Result<Loaded, ConfigError> {
        let id = self.latest_deployment(node).await?;
        self.load(Source::Deployment(id)).await
    }
}

/// Versions of the devices, which carry none in their definition.
pub(crate) fn device_versions(
    versions: &HashMap<Name, String>,
) -> Result<HashMap<String, Version>, ConfigError> {
    versions
        .iter()
        .filter(|((kind, _), _)| *kind == Kind::Device)
        .map(|((_, name), v)| Ok((name.clone(), parse_version(v)?)))
        .collect()
}

/// Write the new versions, a block of rows per statement.
pub(crate) async fn write(
    tx: &Transaction<'_>,
    saved: &[Saved],
    new: &Model,
    user: &str,
    comment: Option<&str>,
) -> Result<(), ConfigError> {
    let templates: HashMap<&str, &Template> =
        new.templates.iter().map(|t| (t.name.as_str(), t)).collect();
    let instances: HashMap<&str, &Instance> =
        new.instances.iter().map(|i| (i.name.as_str(), i)).collect();
    let devices: HashMap<&str, &Device> =
        new.devices.iter().map(|d| (d.name.as_str(), d)).collect();
    for block in saved.chunks(BLOCK) {
        let kinds: Vec<&str> = block.iter().map(|s| s.kind.as_str()).collect();
        let names: Vec<&str> = block.iter().map(|s| s.name.as_str()).collect();
        let versions: Vec<String> = block.iter().map(|s| s.to.to_string()).collect();
        let deleted: Vec<bool> = block.iter().map(|s| s.deleted).collect();
        let details: Vec<String> = block.iter().map(|s| json(&s.details).to_string()).collect();
        let definitions: Vec<String> = block
            .iter()
            .map(|s| {
                let name = s.name.as_str();
                // Deleted, so not in the model: `null`.
                match s.kind {
                    _ if s.deleted => serde_json::Value::Null,
                    Kind::Template => json(&templates.get(name)),
                    Kind::Instance => json(&instances.get(name)),
                    Kind::Device => json(&devices.get(name)),
                }
                .to_string()
            })
            .collect();
        tx.execute(
            "INSERT INTO object_version (kind, name, version, definition, deleted, created_by, comment, details)
             SELECT kind, name, version, definition::jsonb, deleted, $7, $8, details::jsonb
               FROM unnest($1::text[], $2::text[], $3::text[], $4::text[], $5::bool[], $6::text[])
                      AS u (kind, name, version, definition, deleted, details)",
            &[&kinds, &names, &versions, &definitions, &deleted, &details, &user, &comment],
        )
        .await?;
    }
    let (gone, now): (Vec<&Saved>, Vec<&Saved>) = saved.iter().partition(|s| s.deleted);
    for block in gone.chunks(BLOCK) {
        let kinds: Vec<&str> = block.iter().map(|s| s.kind.as_str()).collect();
        let names: Vec<&str> = block.iter().map(|s| s.name.as_str()).collect();
        tx.execute(
            "DELETE FROM object_current c USING unnest($1::text[], $2::text[]) AS u (kind, name)
              WHERE c.kind = u.kind AND c.name = u.name",
            &[&kinds, &names],
        )
        .await?;
    }
    for block in now.chunks(BLOCK) {
        let kinds: Vec<&str> = block.iter().map(|s| s.kind.as_str()).collect();
        let names: Vec<&str> = block.iter().map(|s| s.name.as_str()).collect();
        let versions: Vec<String> = block.iter().map(|s| s.to.to_string()).collect();
        tx.execute(
            "INSERT INTO object_current (kind, name, version)
             SELECT * FROM unnest($1::text[], $2::text[], $3::text[])
             ON CONFLICT (kind, name) DO UPDATE SET version = EXCLUDED.version",
            &[&kinds, &names, &versions],
        )
        .await?;
    }
    Ok(())
}

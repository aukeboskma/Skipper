//! `skipper-runtime --remove-demo <demo-plant.json>...`: take the demo plant out again and leave
//! everything else. Each file has its `demo-displays.json` next to it.
//!
//! An object goes when it has the name and the template of one in the file and belongs to a
//! simulated PLC of the demo: a real PLC has another port. What something of the plant itself
//! still uses stays, and so does a visual that somebody changed. History stays too.

use crate::auth::{Authenticator, Role};
use crate::config::{expand_env, Config};
use crate::demo_users;
use crate::hmi::DocKind;
use crate::hmi_manage;
use anyhow::{bail, Context, Result};
use serde::Deserialize;
use serde_json::{json, Value};
use skipper_audit::{AuditEvent, AuditLog, Category};
use skipper_config::{Changes, ConfigStore};
use skipper_model::deploy::Model;
use skipper_model::{Device, DeviceKind, Instance, Template};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use tokio_postgres::Client;

const USER: &str = "skipper-fleet";
const COMMENT: &str = "--remove-demo";

#[derive(Default)]
struct Demo {
    plants: Vec<Model>,
    docs: Vec<(DocKind, String, Value)>,
    scopes: BTreeSet<String>,
}

#[derive(Deserialize)]
struct Displays {
    documents: Vec<Doc>,
    #[serde(default)]
    step_texts: Vec<crate::steptext::StepText>,
    #[serde(default)]
    text_lists: Vec<crate::texts::TextList>,
}

#[derive(Deserialize)]
struct Doc {
    kind: DocKind,
    name: String,
    doc: Value,
}

fn read(files: &[PathBuf]) -> Result<Demo> {
    let text = |p: &Path| std::fs::read_to_string(p).with_context(|| p.display().to_string());
    let mut demo = Demo::default();
    for f in files {
        demo.plants.push(serde_json::from_str(&text(f)?)?);
        let d: Displays = serde_json::from_str(&text(&f.with_file_name("demo-displays.json"))?)?;
        demo.docs
            .extend(d.documents.into_iter().map(|d| (d.kind, d.name, d.doc)));
        demo.scopes
            .extend(d.step_texts.into_iter().map(|t| t.scope));
        demo.scopes.extend(d.text_lists.into_iter().map(|l| l.name));
    }
    Ok(demo)
}

pub async fn run(cfg: &Config, files: &[PathBuf], keep_users: bool) -> Result<()> {
    let demo = read(files)?;
    let db = cfg
        .config_db
        .as_ref()
        .context("there is no [config_db] in the configuration")?;
    let conn = expand_env(&db.conn)?;
    let store = ConfigStore::connect(&conn).await?;
    let model = store.configured().await?;
    let changes = plan(&model, &demo.plants);
    let count = changes.delete_instances.len();
    if count + changes.delete_templates.len() + changes.delete_devices.len() > 0 {
        // A deploy takes everything along, so also what somebody is still working on.
        let waiting = store.deploy(&db.node, USER, None, true).await?;
        if !waiting.steps.is_empty() {
            bail!("there are changes that are not deployed yet; deploy those first in Engineering, nothing removed");
        }
        store.save(&changes, USER, Some(COMMENT)).await?;
        store.deploy(&db.node, USER, Some(COMMENT), false).await?;
    }
    let left = store.configured().await?;
    let templates = left.templates.iter().map(|t| t.name.as_str()).collect();
    let mut c = skipper_historian::connect(&conn).await?;
    crate::hmi::migrate(&mut c).await?;
    crate::steptext::migrate(&mut c).await?;
    let (gone, kept) = remove_docs(&mut c, &demo.docs, &templates).await?;
    remove_texts(&c, &demo.scopes, &left).await?;
    let (mut users, mut last) = (Vec::new(), false);
    if !keep_users {
        crate::users::migrate(&mut c).await?;
        crate::rights::migrate(&mut c).await?;
        let file = cfg.api.iter().flat_map(|a| &a.users);
        (users, last) =
            remove_users(&c, file.into_iter().any(|u| u.role == Role::Engineer)).await?;
    }
    if let Some(a) = &cfg.audit {
        let log = AuditLog::connect(&expand_env(&a.conn)?).await?;
        let e = AuditEvent::new(Category::Engineering, "demo_removed", USER)
            .details(
                json!({ "objects": changes.delete_instances, "visuals": gone, "users": users }),
            )
            .comment(COMMENT);
        log.record(&e).await?;
    }
    println!(
        "demo: {count} objects, {} visuals and {} users removed",
        gone.len(),
        users.len()
    );
    if !changes.instances.is_empty() {
        let names: Vec<&str> = changes.instances.iter().map(|i| i.name.as_str()).collect();
        println!(
            "moved to the top, because they were in an area of the demo: {}",
            names.join(", ")
        );
    }
    if !kept.is_empty() {
        println!(
            "visuals that stay, because they were changed or something else uses them: {}",
            kept.join(", ")
        );
    }
    if last {
        println!("the account engineer stays, because there is no other engineer: give it a new password");
    }
    Ok(())
}

fn port(d: &Device) -> Option<&str> {
    match &d.kind {
        DeviceKind::S7 { address, .. } => Some(address.rsplit_once(':')?.1),
        _ => None,
    }
}

/// What of the demo can go from `model`.
fn plan(model: &Model, plants: &[Model]) -> Changes {
    let simulated: BTreeSet<&str> = model
        .devices
        .iter()
        .filter(|d| {
            let same = |x: &&Device| x.name == d.name && port(x).is_some() && port(x) == port(d);
            plants.iter().flat_map(|p| &p.devices).any(|x| same(&x))
        })
        .map(|d| d.name.as_str())
        .collect();
    let known: BTreeSet<(&str, &str)> = plants
        .iter()
        .flat_map(|p| &p.instances)
        .map(|i| (i.name.as_str(), i.template.as_str()))
        .collect();
    let (gone, left): (Vec<_>, Vec<_>) = model.instances.iter().partition(|i| {
        known.contains(&(i.name.as_str(), i.template.as_str()))
            && i.device.as_deref().is_none_or(|d| simulated.contains(d))
    });
    // Something of the plant itself in an area or unit of the demo moves to the top.
    let names: BTreeSet<&str> = gone.iter().map(|i| i.name.as_str()).collect();
    let moved = left
        .iter()
        .filter(|i| i.parent.as_deref().is_some_and(|p| names.contains(p)))
        .map(|i| Instance {
            parent: None,
            ..(*i).clone()
        })
        .collect();
    let used: BTreeSet<&str> = gone.iter().map(|i| i.template.as_str()).collect();
    let (mut old, mut stay): (Vec<_>, Vec<_>) = model.templates.iter().partition(|t| {
        let same = |x: &Template| {
            let x = Template {
                version: t.version.clone(),
                ..x.clone()
            };
            x == **t
        };
        let mut files = plants.iter().flat_map(|p| &p.templates);
        files.any(|x| x.name == t.name && (used.contains(t.name.as_str()) || same(x)))
            && !left.iter().any(|i| i.template == t.name)
    });
    while let Some(at) = old
        .iter()
        .position(|o| stay.iter().any(|t| t.parent.as_ref() == Some(&o.name)))
    {
        stay.push(old.swap_remove(at));
    }
    let empty = |d: &&str| !left.iter().any(|i| i.device.as_deref() == Some(*d));
    let strings = |v: Vec<&str>| v.into_iter().map(str::to_string).collect();
    Changes {
        instances: moved,
        delete_instances: strings(gone.iter().map(|i| i.name.as_str()).collect()),
        delete_templates: strings(old.iter().map(|t| t.name.as_str()).collect()),
        delete_devices: strings(simulated.into_iter().filter(empty).collect()),
        ..Default::default()
    }
}

/// Removes the visuals as the screen does, so that they can be put back there. Returns the names
/// of those that went and those that stay.
async fn remove_docs(
    c: &mut Client,
    docs: &[(DocKind, String, Value)],
    templates: &BTreeSet<&str>,
) -> Result<(Vec<String>, Vec<String>)> {
    let tx = c.transaction().await?;
    let mut go: Vec<(DocKind, &str)> = Vec::new();
    let mut kept = BTreeSet::new();
    for (kind, name, _) in docs {
        let Some(row) = tx
            .query_opt(
                "SELECT doc, NOT EXISTS (SELECT 1 FROM hmi_doc o
                                          WHERE o.kind = $1 AND o.name = $2 AND o.saved_by <> $3)
                   FROM hmi_doc WHERE kind = $1 AND name = $2
                  ORDER BY major DESC, minor DESC, patch DESC LIMIT 1",
                &[&kind.as_str(), name, &USER],
            )
            .await?
        else {
            continue;
        };
        let (doc, ours): (Value, bool) = (row.get(0), row.get(1));
        let same = docs
            .iter()
            .any(|(k, n, d)| k == kind && n == name && bare(d) == bare(&doc));
        let held = crate::packages::holding(&tx, kind.as_str(), name).await?;
        // The faceplate or graphic of a template that stays.
        let needed = doc["template"]
            .as_str()
            .is_some_and(|t| templates.contains(t));
        if (ours || same) && held.is_none() && !needed {
            if !go.contains(&(*kind, name)) {
                go.push((*kind, name));
            }
        } else {
            kept.insert(format!("{} {name}", kind.as_str()));
        }
    }
    loop {
        let ours: BTreeSet<(&str, &str)> = go.iter().map(|(k, n)| (k.as_str(), *n)).collect();
        let mut free = Vec::new();
        for (kind, name) in &go {
            let uses = hmi_manage::uses_of(&tx, *kind, name).await?;
            // A button to a display may lead nowhere, but an operator needs the start screen.
            let counts = |k: &str| *kind != DocKind::Display || k == DocKind::Layout.as_str();
            if uses
                .iter()
                .all(|(k, n)| ours.contains(&(k, n)) || !counts(k))
            {
                free.push((*kind, *name));
            } else {
                kept.insert(format!("{} {name}", kind.as_str()));
            }
        }
        let done = free.len() == go.len();
        go = free;
        if done {
            break;
        }
    }
    let mut gone = Vec::new();
    for (kind, name) in &go {
        hmi_manage::remove_visual(&tx, *kind, name, USER).await?;
        gone.push(format!("{} {name}", kind.as_str()));
    }
    tx.commit().await?;
    Ok((gone, kept.into_iter().collect()))
}

/// Without the marks that `--load-displays` leaves out next to visuals of the plant itself.
fn bare(doc: &Value) -> Value {
    let mut d = doc.clone();
    if let Some(o) = d.as_object_mut() {
        o.remove("default");
        o.remove("home");
    }
    d
}

/// The lists that nothing in `left` names any more.
async fn remove_texts(c: &Client, scopes: &BTreeSet<String>, left: &Model) -> Result<()> {
    let model = serde_json::to_string(left)?;
    let old: Vec<&str> = scopes
        .iter()
        .filter(|s| !model.contains(&json!(s).to_string()))
        .map(String::as_str)
        .collect();
    c.execute("DELETE FROM step_text WHERE scope = ANY($1)", &[&old])
        .await?;
    Ok(())
}

/// The accounts whose password is still their name. The last engineer stays; true if there is one.
async fn remove_users(c: &Client, engineer_in_file: bool) -> Result<(Vec<String>, bool)> {
    let all = crate::users::load_enabled(c).await?;
    let auth = Authenticator::new(Vec::new());
    auth.set_db_users(all.clone());
    let demo = |n: &str| demo_users::names().any(|d| d == n) && auth.verify(n, n).is_some();
    let other = engineer_in_file
        || all
            .iter()
            .any(|u| u.role == Role::Engineer && !demo(&u.name));
    let gone: Vec<String> = all
        .iter()
        .filter(|u| demo(&u.name) && (other || u.role != Role::Engineer))
        .map(|u| u.name.clone())
        .collect();
    for sql in [
        "DELETE FROM operate_right WHERE principal_kind = 'user' AND principal = ANY($1)",
        "DELETE FROM app_user WHERE name = ANY($1)",
    ] {
        c.execute(sql, &[&gone]).await?;
    }
    c.execute(
        "DELETE FROM access_role r WHERE name = $1 AND changed_by = $2
            AND NOT EXISTS (SELECT 1 FROM app_user u WHERE u.custom_role = r.name)",
        &[&demo_users::DEPARTMENT_ROLE, &USER],
    )
    .await?;
    let last = !other && all.iter().any(|u| u.role == Role::Engineer);
    Ok((gone, last))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
#[path = "demo_remove_tests.rs"]
mod tests;

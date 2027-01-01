//! Engineering API: edit templates, instances and devices, and deploy, from the browser.
//!
//! Everything here needs the `engineer` role and a configuration database. Saves and
//! deployments are audited exactly like the `skipper` command line tool does.
//!
//! | Route                       | What                                                   |
//! |-----------------------------|--------------------------------------------------------|
//! | `GET /eng`                  | Engineering screen                                     |
//! | `GET /api/eng/model`        | Configured model plus the versions deployed to a node; with `since` only what changed |
//! | `POST /api/eng/preview`     | Validate changes; returns the versions a save would give |
//! | `POST /api/eng/save`        | Validate and save changes (new object versions)        |
//! | `GET /api/eng/tags`         | Resolved tags (PLC addresses) of one configured instance |
//! | `GET /api/eng/plan`         | Deploy plan: configured vs. deployed                   |
//! | `POST /api/eng/deploy`      | Deploy the configured model to a node                  |
//! | `GET /api/eng/history`      | All versions of one object                             |
//! | `GET /api/eng/deployments`  | Latest deployments of a node                           |
//! | `POST /api/eng/import/aveva`| AVEVA Galaxy dump -> Skipper objects, with report and version preview |
//! | `POST /api/eng/import/csv`  | Bulk CSV (one instance per row) -> instances           |
//! | `POST /api/eng/import/dexpi`| DEXPI 2.0 P&ID -> proposed instances, see `dexpi_import` |
//!
//! Imports never save by themselves: the screen adds their result to the pending
//! changes, where the engineer reviews and saves them like any other edit.

use crate::api::{require, ApiState};
use crate::auth::Role;
use axum::extract::{DefaultBodyLimit, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::json;
use skipper_audit::{AuditEvent, Category};
use skipper_config::checkout::Need;
use skipper_config::{Changes, ConfigError, ConfigStore, Kind, Saved};
use skipper_model::resolve::{resolve_instance, Resolver};
use std::collections::BTreeMap;
use std::sync::Arc;

pub type St = Arc<ApiState>;

pub fn routes() -> Router<St> {
    Router::new()
        .route("/eng", get(page))
        .route("/api/eng/model", get(model))
        .route("/eng/model.js", get(model_js))
        .route("/eng/activation.js", get(activation_js))
        .route("/api/eng/preview", post(preview))
        .route("/api/eng/save", post(save))
        .route("/api/eng/tags", get(tags))
        .route("/api/eng/plan", get(plan))
        .route("/api/eng/deploy", post(deploy))
        .route("/api/eng/history", get(history))
        .route("/api/eng/deployments", get(deployments))
        .route("/api/eng/import/aveva", post(import_aveva))
        .route("/api/eng/import/csv", post(import_csv))
        .merge(crate::dexpi_import::routes())
        // Bulk imports and their saves carry thousands of objects.
        .layer(DefaultBodyLimit::max(BODY_LIMIT))
}

/// Largest request the engineering API accepts (a Galaxy dump of a big plant, as base64).
pub const BODY_LIMIT: usize = 512 * 1024 * 1024;

/// Check the role and that a configuration database is configured.
pub fn engineer(
    st: &ApiState,
    headers: &HeaderMap,
) -> Result<(String, Arc<ConfigStore>), Response> {
    let user = require(st, headers, Role::Engineer)?;
    match &st.config {
        Some(c) => Ok((user, c.clone())),
        None => Err((
            StatusCode::NOT_FOUND,
            Json(json!({ "errors": ["this runtime has no [config_db]; engineering is not available"] })),
        )
            .into_response()),
    }
}

/// Map a configuration error to a response the screen can show.
pub fn fail(e: ConfigError) -> Response {
    match e {
        ConfigError::Invalid(errs) => (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({ "errors": errs.iter().map(|e| e.to_string()).collect::<Vec<_>>() })),
        )
            .into_response(),
        ConfigError::NotFound { .. } => (
            StatusCode::NOT_FOUND,
            Json(json!({ "errors": [e.to_string()] })),
        )
            .into_response(),
        ConfigError::CheckedOut(ref l) => {
            let names: Vec<_> = l.iter().map(|(n, by)| format!("{n} ({by})")).collect();
            let body = json!({ "code": "checked_out", "names": names, "errors": [e.to_string()] });
            (StatusCode::CONFLICT, Json(body)).into_response()
        }
        ConfigError::NotCheckedOut(ref names) => {
            let body =
                json!({ "code": "not_checked_out", "names": names, "errors": [e.to_string()] });
            (StatusCode::CONFLICT, Json(body)).into_response()
        }
        other => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "errors": [other.to_string()] })),
        )
            .into_response(),
    }
}

async fn page(State(st): State<St>, headers: HeaderMap) -> Response {
    if let Err(r) = require(&st, &headers, Role::Engineer) {
        return r;
    }
    Html(include_str!("../web/eng.html")).into_response()
}

#[derive(Deserialize)]
struct NodeQ {
    node: Option<String>,
}

async fn activation_js() -> Response {
    let kind = [(
        axum::http::header::CONTENT_TYPE,
        "text/javascript; charset=utf-8",
    )];
    (kind, include_str!("../web/eng-activation.js")).into_response()
}

async fn model_js() -> Response {
    let kind = [(
        axum::http::header::CONTENT_TYPE,
        "text/javascript; charset=utf-8",
    )];
    (kind, include_str!("../web/eng-model.js")).into_response()
}

#[derive(Deserialize)]
struct ModelQ {
    node: Option<String>,
    /// `mark` and `deployment` of an earlier answer: then only what changed since.
    since: Option<f64>,
    #[serde(default)]
    deployment: i64,
}

async fn model(State(st): State<St>, headers: HeaderMap, Query(q): Query<ModelQ>) -> Response {
    let (_, store) = match engineer(&st, &headers) {
        Ok(x) => x,
        Err(r) => return r,
    };
    let node = q.node.unwrap_or_else(|| st.deploy_node.clone());
    let have = q.since.map(|mark| (mark, q.deployment));
    match store.model_since(&node, have).await {
        // Devices carry their version only in the database history; the screen compares content.
        Ok(model) => Json(ModelAnswer { node, model }).into_response(),
        Err(e) => fail(e),
    }
}

/// Written straight to text: a plant is tens of megabytes.
#[derive(serde::Serialize)]
struct ModelAnswer {
    node: String,
    #[serde(flatten)]
    model: skipper_config::since::Since,
}

#[derive(Deserialize)]
struct SaveReq {
    #[serde(default)]
    changes: Changes,
    #[serde(default)]
    comment: Option<String>,
    /// For imports and deleting: enough that nobody else has checked the objects out.
    /// Otherwise the user must have done that.
    #[serde(default)]
    take: bool,
}

async fn preview(State(st): State<St>, headers: HeaderMap, Json(req): Json<SaveReq>) -> Response {
    let (_, store) = match engineer(&st, &headers) {
        Ok(x) => x,
        Err(r) => return r,
    };
    match store.preview(&req.changes).await {
        Ok(saved) => Json(json!({ "saved": saved })).into_response(),
        Err(e) => fail(e),
    }
}

async fn save(State(st): State<St>, headers: HeaderMap, Json(req): Json<SaveReq>) -> Response {
    let (user, store) = match engineer(&st, &headers) {
        Ok(x) => x,
        Err(r) => return r,
    };
    let need = match req.take {
        true => Need::Free,
        false => Need::CheckedOut,
    };
    match save_changes(
        &st,
        &store,
        &user,
        req.changes,
        req.comment.as_deref(),
        need,
    )
    .await
    {
        Ok(saved) => Json(json!({ "saved": saved })).into_response(),
        Err(r) => r,
    }
}

/// Check, save and audit, with the passwords in `changes` encrypted.
pub async fn save_changes(
    st: &ApiState,
    store: &ConfigStore,
    user: &str,
    mut changes: Changes,
    comment: Option<&str>,
    need: Need,
) -> Result<Vec<Saved>, Response> {
    let refuse = |errors: Vec<String>| match errors.is_empty() {
        true => Ok(()),
        false => {
            let body = Json(json!({ "errors": errors }));
            Err((StatusCode::UNPROCESSABLE_ENTITY, body).into_response())
        }
    };
    crate::snmp::protect_all(&mut changes, &st.secrets)?;
    refuse(crate::opcua::protect_all(&mut changes, &st.secrets))?;
    refuse(crate::fetch::protect_all(&mut changes, &st.secrets))?;
    crate::mqtt_receive::protect_all(&mut changes, &st.secrets)?;
    let comment = comment.filter(|c| !c.trim().is_empty());
    match store.save_with(&changes, user, comment, need).await {
        Ok((saved, io)) => {
            crate::io::audit_saved(st, &io, user, comment).await;
            audit_saved(st, &saved, user, comment).await;
            Ok(saved)
        }
        Err(e) => {
            if !matches!(e, ConfigError::Invalid(_)) {
                st.audit
                    .record(AuditEvent::new(Category::Engineering, "save", user).failed(&e))
                    .await;
            }
            Err(fail(e))
        }
    }
}

pub async fn audit_saved(st: &ApiState, saved: &[Saved], user: &str, comment: Option<&str>) {
    let mut events = Vec::with_capacity(saved.len());
    for s in saved {
        let mut e = AuditEvent::new(
            Category::Engineering,
            if s.deleted { "delete" } else { "save" },
            user,
        )
        .object(s.name.clone())
        .attribute(s.kind.as_str())
        .change(
            s.from.as_ref().map(|v| json!(v.to_string())),
            Some(json!(s.to.to_string())),
        )
        .details(json!({ "changes": s.details, "via": "web" }));
        if let Some(c) = comment {
            e = e.comment(c);
        }
        events.push(e);
    }
    st.audit.record_many(events).await;
}

#[derive(Deserialize)]
struct InstQ {
    instance: String,
}

async fn tags(State(st): State<St>, headers: HeaderMap, Query(q): Query<InstQ>) -> Response {
    let (_, store) = match engineer(&st, &headers) {
        Ok(x) => x,
        Err(r) => return r,
    };
    let m = match store.configured().await {
        Ok(m) => m,
        Err(e) => return fail(e),
    };
    let Some(inst) = m.instances.iter().find(|i| i.name == q.instance) else {
        return fail(ConfigError::NotFound {
            kind: "instance",
            name: q.instance,
        });
    };
    let r = match Resolver::new(&m.templates, &m.instances) {
        Ok(r) => r,
        Err(e) => return fail(ConfigError::Invalid(vec![e])),
    };
    let prefix = crate::mqtt_publish::prefix(&st).await;
    match resolve_instance(&r, inst) {
        Ok(tags) => {
            let path = r.path(&inst.name);
            let tags: Vec<_> = tags
                .iter()
                .map(|t| {
                    // The topic this tag gets once publishing is on.
                    let mqtt_topic = t.publish.then(|| {
                        skipper_mqtt::payload::topic(&prefix, [path.as_str(), t.attribute.as_str()])
                    });
                    json!({
                        "name": t.name, "attribute": t.attribute, "data_type": t.data_type.to_string(),
                        "device": t.device, "address": t.address.as_ref().map(|a| a.to_string()), "io_tag": t.io_tag, "calc": t.calc, "internal": t.internal,
                        "access": t.access, "historize": t.historize, "log_deadband": t.log_deadband,
                        "publish": t.publish, "publish_deadband": t.publish_deadband, "mqtt_topic": mqtt_topic,
                        "scan_group": t.scan_group, "unit": t.unit, "alarms": t.alarms.len(),
                    })
                })
                .collect();
            Json(json!({ "path": path, "tags": tags })).into_response()
        }
        Err(e) => fail(ConfigError::Invalid(vec![e])),
    }
}

async fn plan(State(st): State<St>, headers: HeaderMap, Query(q): Query<NodeQ>) -> Response {
    let (_, store) = match engineer(&st, &headers) {
        Ok(x) => x,
        Err(r) => return r,
    };
    let node = q.node.unwrap_or_else(|| st.deploy_node.clone());
    match store.deploy(&node, "", None, true).await {
        Ok(p) => {
            // Nodes that share the PLCs are deployed together.
            let mut nodes: Vec<String> = match store.nodes().await {
                Ok(l) => l.into_iter().map(|n| n.name).collect(),
                Err(e) => return fail(e),
            };
            if !nodes.contains(&node) {
                nodes = vec![node.clone()];
            }
            Json(json!({ "node": node, "nodes": nodes, "plan": p })).into_response()
        }
        Err(e) => fail(e),
    }
}

#[derive(Deserialize)]
struct DeployReq {
    node: Option<String>,
    #[serde(default)]
    comment: Option<String>,
    /// Message for the operators; the first line is its title.
    #[serde(default)]
    notice: Option<String>,
}

async fn deploy(State(st): State<St>, headers: HeaderMap, Json(req): Json<DeployReq>) -> Response {
    let (user, store) = match engineer(&st, &headers) {
        Ok(x) => x,
        Err(r) => return r,
    };
    let node = req.node.unwrap_or_else(|| st.deploy_node.clone());
    let (comment, notice) = (req.comment.as_deref(), req.notice.as_deref());
    match deploy_all(&st, &store, &user, &node, comment, notice).await {
        Ok(p) => {
            let id = store.latest_deployment(&node).await.ok().flatten();
            Json(json!({ "node": node, "deployment": id, "plan": p })).into_response()
        }
        Err(e) => fail(e),
    }
}

/// Deploy everything that is configured, audited and with the message for the operators.
pub async fn deploy_all(
    st: &ApiState,
    store: &ConfigStore,
    user: &str,
    node: &str,
    comment: Option<&str>,
    notice: Option<&str>,
) -> Result<skipper_model::deploy::DeployPlan, ConfigError> {
    let comment = comment.filter(|c| !c.trim().is_empty());
    let event = AuditEvent::new(Category::Engineering, "deploy", user).object(node.to_string());
    match store.deploy(node, user, comment, false).await {
        Ok(p) => {
            let mut e = event.details(serde_json::to_value(&p).unwrap_or_default());
            if let Some(c) = comment {
                e = e.comment(c);
            }
            st.audit.record(e).await;
            crate::notices::deployed(st, user, notice, &p).await;
            Ok(p)
        }
        Err(e) => {
            st.audit.record(event.failed(&e)).await;
            Err(e)
        }
    }
}

#[derive(Deserialize)]
struct HistQ {
    kind: String,
    name: String,
}

async fn history(State(st): State<St>, headers: HeaderMap, Query(q): Query<HistQ>) -> Response {
    let (_, store) = match engineer(&st, &headers) {
        Ok(x) => x,
        Err(r) => return r,
    };
    let kind = match q.kind.as_str() {
        "template" => Kind::Template,
        "instance" => Kind::Instance,
        "device" => Kind::Device,
        _ => {
            return (
                StatusCode::BAD_REQUEST,
                "kind must be template, instance or device",
            )
                .into_response()
        }
    };
    match store.history(kind, &q.name).await {
        Ok(h) => Json(h).into_response(),
        Err(e) => fail(e),
    }
}

async fn deployments(State(st): State<St>, headers: HeaderMap, Query(q): Query<NodeQ>) -> Response {
    let (_, store) = match engineer(&st, &headers) {
        Ok(x) => x,
        Err(r) => return r,
    };
    let node = q.node.unwrap_or_else(|| st.deploy_node.clone());
    match store.deployments(&node, 20).await {
        Ok(d) => Json(d).into_response(),
        Err(e) => fail(e),
    }
}

#[derive(Deserialize)]
struct AvevaReq {
    /// The dump file, base64 encoded (it is often UTF-16).
    #[serde(default)]
    data: String,
    /// Several dump files read as one (a unit and its contained objects), base64.
    #[serde(default)]
    files: Vec<String>,
    #[serde(default)]
    options: skipper_aveva::Options,
    /// Leave out templates and objects that already exist in Skipper.
    #[serde(default)]
    skip_existing: bool,
}

/// How many versions a preview lists one by one.
const PREVIEW_LIST: usize = 500;

async fn import_aveva(
    State(st): State<St>,
    headers: HeaderMap,
    Json(req): Json<AvevaReq>,
) -> Response {
    use base64::Engine;
    let (_, store) = match engineer(&st, &headers) {
        Ok(x) => x,
        Err(r) => return r,
    };
    let bad = |m: String| (StatusCode::BAD_REQUEST, Json(json!({ "errors": [m] }))).into_response();
    let mut files = req.files;
    if !req.data.trim().is_empty() {
        files.insert(0, req.data);
    }
    if files.is_empty() {
        return bad("no file".to_string());
    }
    let mut contents = Vec::with_capacity(files.len());
    for (n, f) in files.iter().enumerate() {
        match base64::engine::general_purpose::STANDARD.decode(f.trim()) {
            Ok(b) => contents.push(b),
            Err(e) => return bad(format!("file {}: {e}", n + 1)),
        }
    }
    let refs: Vec<&[u8]> = contents.iter().map(Vec::as_slice).collect();
    let dump = match skipper_aveva::parse_many(&refs) {
        Ok(d) => d,
        Err(e) => return bad(e.to_string()),
    };
    let conv = skipper_aveva::convert(&dump, &req.options);
    let configured = match store.configured().await {
        Ok(m) => m,
        Err(e) => return fail(e),
    };
    let mut report = conv.report;
    let has = |names: &[String], n: &str| names.iter().any(|x| x == n);
    let tpl_names: Vec<String> = configured
        .templates
        .iter()
        .map(|t| t.name.clone())
        .collect();
    let inst_names: Vec<String> = configured
        .instances
        .iter()
        .map(|i| i.name.clone())
        .collect();
    let dev_names: Vec<String> = configured.devices.iter().map(|d| d.name.clone()).collect();
    let mut changes = Changes {
        templates: conv.templates,
        instances: conv.instances,
        devices: Vec::new(),
        ..Default::default()
    };
    // Areas the import creates use the existing `Area` template when there is one.
    if has(&tpl_names, skipper_aveva::convert::AREA_TEMPLATE) {
        changes
            .templates
            .retain(|t| t.name != skipper_aveva::convert::AREA_TEMPLATE);
    }
    let (mut skipped_t, mut skipped_i) = (0usize, 0usize);
    if req.skip_existing {
        changes.templates.retain(|t| {
            let keep = !has(&tpl_names, &t.name);
            skipped_t += usize::from(!keep);
            keep
        });
        changes.instances.retain(|i| {
            let keep = !has(&inst_names, &i.name);
            skipped_i += usize::from(!keep);
            keep
        });
    }
    // Existing PLCs keep their settings (scan groups); only new ones are created.
    for d in conv.devices {
        if has(&dev_names, &d.name) {
            report.warnings.push(format!(
                "PLC `{}` already exists: its settings are kept, the IP address from the import is ignored",
                d.name
            ));
        } else {
            changes.devices.push(d);
        }
    }
    let mut missing: BTreeMap<String, usize> = BTreeMap::new();
    for i in &changes.instances {
        if let Some(d) = &i.device {
            if !has(&dev_names, d) && !changes.devices.iter().any(|x| &x.name == d) {
                *missing.entry(d.clone()).or_default() += 1;
            }
        }
    }
    let (saved, errors) = match store.preview(&changes).await {
        Ok(s) => (s, Vec::new()),
        Err(ConfigError::Invalid(errs)) => (
            Vec::new(),
            errs.iter()
                .take(200)
                .map(|e| e.to_string())
                .collect::<Vec<_>>(),
        ),
        Err(e) => return fail(e),
    };
    let count = |kind: Kind, new: bool| {
        saved
            .iter()
            .filter(|s| s.kind == kind && s.from.is_none() == new && !s.deleted)
            .count()
    };
    let summary = json!({
        "templates_new": count(Kind::Template, true), "templates_changed": count(Kind::Template, false),
        "instances_new": count(Kind::Instance, true), "instances_changed": count(Kind::Instance, false),
        "devices_new": count(Kind::Device, true),
        "skipped_templates": skipped_t, "skipped_instances": skipped_i,
    });
    // Templates first: their version changes matter most.
    let mut listed: Vec<&Saved> = saved.iter().filter(|s| s.kind == Kind::Template).collect();
    listed.extend(
        saved
            .iter()
            .filter(|s| s.kind != Kind::Template && s.from.is_some()),
    );
    listed.truncate(PREVIEW_LIST);
    Json(json!({
        "sections": dump.sections.len(),
        "changes": changes,
        "report": report,
        "missing_devices": missing,
        "summary": summary,
        "versions": listed,
        "errors": errors,
    }))
    .into_response()
}

#[derive(Deserialize)]
struct CsvReq {
    text: String,
}

async fn import_csv(State(st): State<St>, headers: HeaderMap, Json(req): Json<CsvReq>) -> Response {
    if let Err(r) = engineer(&st, &headers) {
        return r;
    }
    match skipper_model::bulk::from_csv(&req.text) {
        Ok(instances) => Json(json!({ "instances": instances })).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "errors": [e.to_string()] })),
        )
            .into_response(),
    }
}

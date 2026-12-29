//! Read-only DEXPI preview. Objects are completed and saved through the normal editor.
use crate::eng::{engineer, fail, St};
use axum::extract::{DefaultBodyLimit, FromRequest, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{json, Value};
use skipper_dexpi::{Inventory, Mapping};
use skipper_model::deploy::Model;
use skipper_model::resolve::Resolver;
use skipper_model::Instance;
use std::collections::{BTreeMap, HashMap, HashSet};

const MAX_XML: usize = 32 * 1024 * 1024;
static PARSING: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);

pub fn routes() -> Router<St> {
    Router::new()
        .route("/eng/dexpi.js", get(script))
        .route("/api/eng/import/dexpi", post(preview))
        // JSON escaping can expand an XML file by up to six times.
        .layer(DefaultBodyLimit::max(6 * MAX_XML + 1024 * 1024))
}

async fn script(State(st): State<St>, headers: HeaderMap) -> Response {
    if let Err(r) = crate::api::require(&st, &headers, crate::auth::Role::Engineer) {
        return r;
    }
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        include_str!("../web/eng-dexpi.js"),
    )
        .into_response()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    xml: String,
    mapping: Option<Mapping>,
    mapping_text: Option<String>,
}

fn error(status: StatusCode, message: impl ToString) -> Response {
    (status, Json(json!({"errors": [message.to_string()]}))).into_response()
}

async fn preview(State(st): State<St>, http: axum::extract::Request) -> Response {
    // Before the body: a file of 32 MB is only read for an engineer.
    let (_, store) = match engineer(&st, http.headers()) {
        Ok(x) => x,
        Err(r) => return r,
    };
    let Json(req) = match Json::<Request>::from_request(http, &()).await {
        Ok(x) => x,
        Err(e) => return error(e.status(), e.body_text()),
    };
    if req.xml.len() > MAX_XML
        || req
            .mapping_text
            .as_ref()
            .is_some_and(|s| s.len() > 256 * 1024)
    {
        return error(
            StatusCode::PAYLOAD_TOO_LARGE,
            "DEXPI file or mapping is too large",
        );
    }
    let Ok(permit) = PARSING.try_acquire() else {
        return error(
            StatusCode::TOO_MANY_REQUESTS,
            "another DEXPI file is being read; try again",
        );
    };
    let model = match store.configured().await {
        Ok(m) => m,
        Err(e) => return fail(e),
    };
    match tokio::task::spawn_blocking(move || {
        let _permit = permit;
        propose(req, &model)
    })
    .await
    {
        Ok(Ok(result)) => Json(result).into_response(),
        Ok(Err(e)) => error(StatusCode::BAD_REQUEST, e),
        Err(_) => error(StatusCode::INTERNAL_SERVER_ERROR, "DEXPI import failed"),
    }
}

fn propose(req: Request, model: &Model) -> Result<Value, String> {
    if req.mapping.is_some() && req.mapping_text.is_some() {
        return Err("provide mapping or mapping_text, not both".into());
    }
    let inventory = Inventory::parse(&req.xml).map_err(|e| e.to_string())?;
    let levels: HashMap<_, _> = model
        .templates
        .iter()
        .map(|t| (t.name.clone(), t.level))
        .collect();
    // Templates of the standard hierarchy that do not exist here, so that it is left out.
    let mut no_hierarchy = Vec::new();
    let mut mapping: Mapping = match (req.mapping, req.mapping_text) {
        (Some(m), _) => m,
        (_, Some(text)) if text.trim_start().starts_with('{') => {
            serde_json::from_str(&text).map_err(|e| e.to_string())?
        }
        (_, Some(text)) => toml::from_str(&text).map_err(|e| e.to_string())?,
        _ => {
            let mut m: Mapping =
                toml::from_str(include_str!("../../../deploy/examples/dexpi-mapping.toml"))
                    .map_err(|e| e.to_string())?;
            // Suggest only templates that really exist; let the engineer choose the rest.
            for group in [&mut m.equipment, &mut m.instruments, &mut m.components] {
                group.retain(|_, name| levels.contains_key(name));
            }
            if let Some(h) = &m.hierarchy {
                no_hierarchy = std::iter::once(&h.area_template)
                    .chain(&h.cell_template)
                    .filter(|t| !levels.contains_key(*t))
                    .cloned()
                    .collect();
            }
            if !no_hierarchy.is_empty() {
                m.hierarchy = None;
            }
            m
        }
    };
    mapping.expand_components(&inventory);
    let root = mapping.hierarchy.as_ref().and_then(|h| h.root.as_deref());
    let root_level = match root {
        Some(name) => Some(
            *model
                .instances
                .iter()
                .find(|i| i.name == name)
                .and_then(|i| levels.get(&i.template))
                .ok_or_else(|| format!("unknown hierarchy root: {name}"))?,
        ),
        None => None,
    };
    let mut plan = mapping
        .plan(&inventory, &levels, root_level)
        .map_err(|e| e.to_string())?;
    let existing_names: HashSet<_> = model.instances.iter().map(|i| i.name.as_str()).collect();
    let mut existing = Vec::new();
    plan.instances.retain(|i| {
        if existing_names.contains(i.name.as_str()) {
            existing.push(i.name.clone());
            false
        } else {
            true
        }
    });
    let mut groups: BTreeMap<&str, BTreeMap<String, usize>> =
        ["equipment", "instruments", "components"]
            .into_iter()
            .map(|k| (k, BTreeMap::new()))
            .collect();
    for (group, class) in inventory
        .equipment
        .iter()
        .map(|i| ("equipment", i.class.clone()))
        .chain(
            inventory
                .instruments
                .iter()
                .map(|i| ("instruments", i.letters.clone())),
        )
        .chain(
            inventory
                .components
                .iter()
                .map(|i| ("components", Mapping::component_key(i))),
        )
    {
        *groups.entry(group).or_default().entry(class).or_default() += 1;
    }
    let mut templates: Vec<_> = levels.keys().cloned().collect();
    templates.sort();
    Ok(
        json!({"name": inventory.name, "version": inventory.version, "groups": groups,
        "untagged": inventory.untagged_equipment + inventory.untagged_instruments + inventory.untagged_components,
        "mapping": mapping, "templates": templates, "no_hierarchy": no_hierarchy, "csv": to_csv(&plan.instances, model),
        "plan": plan, "existing": existing}),
    )
}

/// The proposal for Excel, with an empty column for every parameter its templates ask for.
/// The bulk import reads the completed file.
fn to_csv(instances: &[Instance], model: &Model) -> String {
    let mut params: HashMap<&str, Vec<String>> = HashMap::new();
    if let Ok(resolver) = Resolver::new(&model.templates, &[]) {
        for i in instances {
            params.entry(&i.template).or_insert_with(|| {
                // An unknown template is already reported in the plan.
                resolver
                    .effective(&i.template)
                    .map(|(_, p)| p)
                    .unwrap_or_default()
            });
        }
    }
    let rows: Vec<Instance> = instances
        .iter()
        .map(|i| {
            let mut row = i.clone();
            // The CSV has no quoting; a description comes from the drawing as it is.
            row.description = row.description.replace([';', '\r', '\n'], " ");
            for p in params.get(i.template.as_str()).into_iter().flatten() {
                row.parameters.entry(p.clone()).or_default();
            }
            row
        })
        .collect();
    skipper_model::bulk::to_csv(&rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{headers, state};
    use axum::body::Body;
    use axum::http::Request as HttpRequest;
    use tower::ServiceExt;

    fn request(mapping_text: &str) -> Request {
        Request {
            xml: include_str!("../../../crates/skipper-dexpi/tests/data/mini.xml").into(),
            mapping: None,
            mapping_text: Some(mapping_text.into()),
        }
    }

    fn model() -> Model {
        serde_json::from_value(
            json!({"templates": [{"name": "Tank", "level": "unit"}], "instances": []}),
        )
        .expect("model")
    }

    #[test]
    fn preview_filters_existing_and_reports_unmapped() {
        let mut m = model();
        let req = || request("[equipment]\nTank='Tank'");
        let first = propose(req(), &m).expect("preview");
        let instances: Vec<skipper_model::Instance> =
            serde_json::from_value(first["plan"]["instances"].clone()).expect("instances");
        assert!(!instances.is_empty());
        assert!(!first["plan"]["unmapped"]
            .as_object()
            .expect("unmapped")
            .is_empty());
        m.instances = instances;
        let again = propose(req(), &m).expect("preview");
        assert_eq!(again["plan"]["instances"], json!([]));
        assert_eq!(
            again["existing"].as_array().expect("existing").len(),
            m.instances.len()
        );
    }

    #[test]
    fn invalid_xml_mapping_and_root_are_rejected() {
        let m = model();
        let mut req = request("");
        req.xml = "<PlantModel/>".into();
        assert!(propose(req, &m).expect_err("Proteus").contains("DEXPI 1.x"));
        assert!(propose(request("not toml"), &m).is_err());
        let text = "[hierarchy]\npattern='.*'\narea='A'\narea_template='Tank'\nroot='missing'";
        assert!(propose(request(text), &m)
            .expect_err("root")
            .contains("unknown hierarchy root"));
    }

    #[test]
    fn csv_has_a_column_for_every_parameter_and_can_be_read_back() {
        let m: Model = serde_json::from_value(json!({"templates": [
            {"name": "Base", "level": "unit", "parameters": ["db"]},
            {"name": "Tank", "level": "unit", "parent": "Base", "parameters": ["base"]}
        ], "instances": []}))
        .expect("model");
        let r = propose(request("[equipment]\nTank='Tank'"), &m).expect("preview");
        let csv = r["csv"].as_str().expect("csv");
        assert_eq!(
            csv.lines().next(),
            Some("name;template;parent;device;description;base;db;dexpi_id")
        );
        let back = skipper_model::bulk::from_csv(csv).expect("read back");
        assert_eq!(json!(back), r["plan"]["instances"]);

        let mut odd = back;
        odd[0].description = "Buffer; cold\nside".into();
        let back = skipper_model::bulk::from_csv(&to_csv(&odd, &m)).expect("read back");
        assert_eq!(back[0].description, "Buffer  cold side");
    }

    #[test]
    fn standard_mapping_says_which_hierarchy_templates_are_missing() {
        let mut req = request("");
        req.mapping_text = None;
        let r = propose(req, &model()).expect("preview");
        assert_eq!(r["no_hierarchy"], json!(["Area", "Proceslijn"]));
        assert_eq!(r["mapping"]["hierarchy"], Value::Null);
    }

    #[test]
    fn missing_templates_and_json_mapping_are_reported() {
        let r = propose(request(r#"{"equipment":{"Tank":"Missing"}}"#), &model()).expect("preview");
        assert_eq!(r["plan"]["unknown_templates"], json!(["Missing"]));
        assert_eq!(r["plan"]["instances"][0]["template"], "Missing");
    }

    #[tokio::test]
    async fn preview_requires_engineer() {
        let st = state("unused".into());
        // Not JSON: the role is checked before the body is read.
        let mut req = HttpRequest::builder()
            .method("POST")
            .uri("/api/eng/import/dexpi")
            .body(Body::from("no json"))
            .expect("request");
        *req.headers_mut() = headers("viewer");
        req.headers_mut().insert(
            header::CONTENT_TYPE,
            "application/json".parse().expect("header"),
        );
        let response = routes()
            .with_state(st)
            .oneshot(req)
            .await
            .expect("response");
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
    }
}

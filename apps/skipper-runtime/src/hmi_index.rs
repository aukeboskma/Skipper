//! What the viewer (`/hmi`) needs to open the first display quickly, see
//! `docs/screen-layout.md`: one list with what the menus and tabs want to know of every
//! display, so that a browser does not have to read all the documents for it.
//!
//! | Route                | Role   | What                                                   |
//! |----------------------|--------|--------------------------------------------------------|
//! | `GET /api/hmi/index` | viewer | Displays and layouts, with area, objects and submenus  |
//! | `GET /hmi/open.js`   | viewer | First display, and loading the rest behind it          |
//!
//! `?package=` works as for `GET /api/hmi/list` ([`crate::hmi`]).

use crate::api::{require, ApiState};
use crate::auth::Role;
use crate::hmi::{client, db_err};
use crate::roles::Scope;
use axum::extract::{Query, State};
use axum::http::{header, HeaderMap};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::sync::Arc;

type St = Arc<ApiState>;

/// Above this many bytes as stored, a symbol is a drawing for one display. The library then
/// only gives its name, and the viewer reads it with the display that needs it.
pub const LARGE_SYMBOL: i32 = 16 * 1024;

pub fn routes() -> Router<St> {
    Router::new()
        .route("/api/hmi/index", get(index))
        .route("/hmi/open.js", get(script))
}

async fn script(State(st): State<St>, headers: HeaderMap) -> Response {
    if let Err(r) = require(&st, &headers, Role::Viewer) {
        return r;
    }
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        include_str!("../web/hmi-open.js"),
    )
        .into_response()
}

#[derive(Deserialize)]
struct IndexQ {
    package: Option<i64>,
}

async fn index(State(st): State<St>, headers: HeaderMap, Query(q): Query<IndexQ>) -> Response {
    if let Err(r) = require(&st, &headers, Role::Viewer) {
        return r;
    }
    let engineer = require(&st, &headers, Role::Engineer).is_ok();
    let c = match client(&st).await {
        Ok(c) => c,
        Err(r) => return r,
    };
    let package = match crate::packages::testing(&st, &headers, &c, q.package).await {
        Ok(p) => p,
        Err(r) => return r,
    };
    // Only of a document that is not released the newest version counts.
    let rows = c
        .query(
            "WITH newest AS (
                 SELECT DISTINCT ON (kind, name) kind, name, major, minor, patch FROM hmi_doc
                 WHERE kind IN ('display', 'layout')
                 ORDER BY kind, name, major DESC, minor DESC, patch DESC)
             SELECT n.kind, n.name, r.version, format('%s.%s.%s', n.major, n.minor, n.patch),
                    coalesce(rd.doc, d.doc)
             FROM newest n
             JOIN hmi_doc d USING (kind, name, major, minor, patch)
             LEFT JOIN hmi_released($1) r ON r.kind = n.kind AND r.name = n.name
             LEFT JOIN hmi_doc rd ON rd.kind = r.kind AND rd.name = r.name
              AND format('%s.%s.%s', rd.major, rd.minor, rd.patch) = r.version
             WHERE $2 OR r.version IS NOT NULL
             ORDER BY n.kind, n.name",
            &[&package, &engineer],
        )
        .await;
    let rows = match rows {
        Ok(r) => r,
        Err(e) => return db_err(e),
    };
    let scope = Scope::asking(&st, &headers);
    let docs: Vec<Value> = rows
        .iter()
        .filter_map(|r| {
            let (kind, name): (&str, &str) = (r.get(0), r.get(1));
            let doc: Value = r.get(4);
            if kind == "display" && !scope.sees_document(&doc) {
                return None;
            }
            let mut e = entry(kind, name, doc);
            e["released"] = json!(r.get::<_, Option<String>>(2));
            e["latest"] = json!(r.get::<_, String>(3));
            Some(e)
        })
        .collect();
    Json(json!({ "engineer": engineer, "docs": docs })).into_response()
}

/// One line of the index.
fn entry(kind: &str, name: &str, doc: Value) -> Value {
    let mut e = json!({
        "kind": kind,
        "name": name,
        "title": doc.get("title").and_then(Value::as_str).unwrap_or(name),
        "title_i18n": doc.get("title_i18n"),
    });
    if kind == "layout" {
        e["doc"] = doc;
        return e;
    }
    let area = match &doc["area"] {
        Value::Null => String::new(),
        Value::String(s) => s.trim().to_string(),
        other => other.to_string(),
    };
    e["area"] = json!(area);
    e["order"] = doc["order"].clone();
    e["home"] = json!(doc["home"] == json!(true));
    e["templates"] = json!(doc["template"].as_str().into_iter().collect::<Vec<_>>());
    e["objects"] = json!(objects(&doc));
    e["submenus"] = json!(submenus(&doc));
    e
}

fn list<'a>(doc: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    doc.get(key).and_then(Value::as_array).into_iter().flatten()
}

/// The objects on a display, for the alarm marks in the menus.
fn objects(doc: &Value) -> BTreeSet<&str> {
    let mut out = BTreeSet::new();
    for e in list(doc, "elements") {
        out.extend(e.get("object").and_then(Value::as_str));
        let tag = e.get("tag").and_then(Value::as_str);
        out.extend(tag.and_then(|t| t.rsplit_once('.')).map(|(o, _)| o));
    }
    if let Some(groups) = doc.get("groups").and_then(Value::as_object) {
        out.extend(groups.values().filter_map(|g| g.get("object")?.as_str()));
    }
    out.remove("");
    out
}

/// The menus that buttons on this display put in a fixed area of the layout.
fn submenus(doc: &Value) -> BTreeSet<&str> {
    list(doc, "elements")
        .filter_map(|e| e.get("action"))
        .filter(|a| a.get("type").and_then(Value::as_str) == Some("area"))
        .filter_map(|a| a.get("target")?.as_str())
        .filter(|t| !t.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_has_what_the_menus_need() {
        let e = entry(
            "display",
            "Tanks",
            json!({
                "title": "Tanks", "area": " Storage ", "order": 2, "home": true,
                "elements": [
                    { "id": "a", "object": "TA100100" },
                    { "id": "b", "tag": "TA100200.Level" },
                    { "id": "c", "object": "", "action": { "type": "area", "target": "Submenu" } },
                    { "id": "d", "action": { "type": "display", "target": "Other" } }
                ],
                "groups": { "g": { "object": "PU100300" } }
            }),
        );
        assert_eq!(e["objects"], json!(["PU100300", "TA100100", "TA100200"]));
        assert_eq!(e["submenus"], json!(["Submenu"]));
        assert_eq!(e["area"], json!("Storage"));
        assert_eq!(e["home"], json!(true));
        assert!(e.get("doc").is_none());
    }

    #[test]
    fn a_layout_comes_along_as_a_whole() {
        let doc = json!({ "title": "Room", "default": true, "start": "Tanks", "areas": [] });
        let e = entry("layout", "Room", doc);
        assert_eq!(e["doc"]["start"], json!("Tanks"));
        let bare = entry("display", "Bare", json!({ "template": "Tank" }));
        assert_eq!(bare["title"], json!("Bare"));
        assert_eq!(bare["templates"], json!(["Tank"]));
    }
}

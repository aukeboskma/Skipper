//! Pictures of process displays, sent once.
//!
//! A display or symbol holds its pictures itself (`data:` URLs), so that it can be copied,
//! exported and edited as one document. Displays taken over from AVEVA often hold the same
//! large picture, which the viewer then read again with every display. With `?images=ref`,
//! `GET /api/hmi/doc` gives the address of a picture instead, made from its content: the same
//! picture has the same address everywhere, and the browser keeps it.
//!
//! | Route                       | Role   | What                                        |
//! |-----------------------------|--------|---------------------------------------------|
//! | `GET /api/hmi/image/{hash}` | viewer | A picture of a released display or symbol   |
//!
//! What is stored does not change. The pictures are kept in memory; after a restart they are
//! read again from the released documents when somebody asks for one.

use crate::api::{require, ApiState};
use crate::auth::Role;
use crate::hmi::{client, db_err, err};
use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use base64::Engine;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

type St = Arc<ApiState>;

const ROUTE: &str = "/api/hmi/image/";
/// Smaller pictures stay in the document: a request of their own costs more.
const SMALLEST: usize = 4 * 1024;
/// With more than this in memory, start again.
const MOST: usize = 128 * 1024 * 1024;
/// Time between two searches of all documents.
const SEARCH: Duration = Duration::from_secs(30);

pub fn routes() -> Router<St> {
    Router::new().route("/api/hmi/image/{hash}", get(image))
}

type Picture = (&'static str, Bytes);

#[derive(Default)]
struct Store {
    pictures: HashMap<String, Picture>,
    bytes: usize,
}

impl Store {
    fn add(&mut self, hash: String, p: Picture) {
        if self.bytes + p.1.len() > MOST {
            *self = Store::default();
        }
        let n = p.1.len();
        if self.pictures.insert(hash, p).is_none() {
            self.bytes += n;
        }
    }
}

static STORE: Mutex<Option<Store>> = Mutex::new(None);
static SEARCHED: tokio::sync::Mutex<Option<Instant>> = tokio::sync::Mutex::const_new(None);

fn with<T>(f: impl FnOnce(&mut Store) -> T) -> T {
    let mut s = STORE.lock().unwrap_or_else(PoisonError::into_inner);
    f(s.get_or_insert_default())
}

fn find(hash: &str) -> Option<Picture> {
    with(|s| s.pictures.get(hash).cloned())
}

fn read(href: &str) -> Option<Picture> {
    let (kind, data) = href.strip_prefix("data:")?.split_once(";base64,")?;
    let kind = ["image/png", "image/jpeg", "image/svg+xml"]
        .into_iter()
        .find(|k| *k == kind)?;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data)
        .ok()?;
    Some((kind, bytes.into()))
}

/// Replace the pictures in `doc` by their address.
pub fn refer(doc: &mut Value) {
    match doc {
        Value::Array(l) => l.iter_mut().for_each(refer),
        Value::Object(m) => {
            for (k, v) in m.iter_mut() {
                match v {
                    Value::String(s) if k == "href" && s.len() >= SMALLEST => {
                        // What cannot be read stays as it is.
                        let Some(p) = read(s) else { continue };
                        let hash = Sha256::digest(s.as_bytes())
                            .iter()
                            .map(|b| format!("{b:02x}"))
                            .collect::<String>();
                        *s = format!("{ROUTE}{hash}");
                        with(|st| st.add(hash, p));
                    }
                    Value::Array(_) | Value::Object(_) => refer(v),
                    _ => {}
                }
            }
        }
        _ => {}
    }
}

async fn image(State(st): State<St>, headers: HeaderMap, Path(hash): Path<String>) -> Response {
    if let Err(r) = require(&st, &headers, Role::Viewer) {
        return r;
    }
    let mut found = find(&hash);
    if found.is_none() {
        // One search at a time; who waited for it finds the picture afterwards.
        let mut last = SEARCHED.lock().await;
        found = find(&hash);
        if found.is_none() && last.is_none_or(|t| t.elapsed() > SEARCH) {
            if let Err(r) = search(&st).await {
                return r;
            }
            *last = Some(Instant::now());
            found = find(&hash);
        }
    }
    let Some((kind, bytes)) = found else {
        return err(StatusCode::NOT_FOUND, "no such picture");
    };
    (
        [
            (header::CONTENT_TYPE, kind),
            // The address belongs to the content, so it never changes.
            (
                header::CACHE_CONTROL,
                "private, max-age=31536000, immutable",
            ),
            // An SVG opened by itself runs no scripts and reads nothing.
            (
                header::CONTENT_SECURITY_POLICY,
                "default-src 'none'; style-src 'unsafe-inline'; img-src data:; sandbox",
            ),
        ],
        bytes,
    )
        .into_response()
}

/// Reads the pictures of all released displays and symbols, one document at a time.
async fn search(st: &ApiState) -> Result<(), Response> {
    let c = client(st).await?;
    let docs = c
        .query(
            "SELECT kind, name, version FROM hmi_released(NULL) WHERE kind IN ('display', 'symbol')",
            &[],
        )
        .await
        .map_err(db_err)?;
    for d in &docs {
        let (kind, name, version): (&str, &str, &str) = (d.get(0), d.get(1), d.get(2));
        let row = c
            .query_opt(
                "SELECT doc FROM hmi_doc WHERE kind = $1 AND name = $2
                  AND format('%s.%s.%s', major, minor, patch) = $3 AND pg_column_size(doc) > 2048",
                &[&kind, &name, &version],
            )
            .await
            .map_err(db_err)?;
        if let Some(r) = row {
            refer(&mut r.get::<_, Value>(0));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn url(kind: &str, fill: u8) -> String {
        let data = base64::engine::general_purpose::STANDARD.encode(vec![fill; 5000]);
        format!("data:{kind};base64,{data}")
    }

    #[test]
    fn the_same_picture_gets_one_address_and_the_rest_stays() {
        let (a, b) = (url("image/png", 1), url("image/svg+xml", 2));
        let small = "data:image/png;base64,AAAA";
        let mut doc = json!({ "shapes": [
            { "type": "image", "href": a, "x": 1 }, { "type": "image", "href": a },
            { "type": "image", "href": b }, { "type": "image", "href": small },
            { "type": "text", "text": a },
        ] });
        refer(&mut doc);
        let at = |i: usize| doc["shapes"][i]["href"].as_str().expect("href");
        assert_eq!(at(0), at(1));
        assert_ne!(at(0), at(2));
        assert_eq!(at(3), small);
        assert_eq!(doc["shapes"][4]["text"], json!(a));
        assert_eq!(doc["shapes"][0]["x"], json!(1));
        let (kind, bytes) =
            find(at(2).strip_prefix(ROUTE).expect("address")).expect("picture in memory");
        assert_eq!((kind, bytes.len(), bytes[0]), ("image/svg+xml", 5000, 2));
    }

    #[test]
    fn only_pictures_get_an_address() {
        let html = url("text/html", 1);
        let bad = format!("data:image/png;base64,{}", "?".repeat(5000));
        let mut doc = json!([{ "href": html }, { "href": bad }]);
        let before = doc.clone();
        refer(&mut doc);
        assert_eq!(doc, before);
    }

    #[test]
    fn memory_is_bounded() {
        let mut s = Store::default();
        let big = Bytes::from(vec![0; MOST / 2 - 1]);
        for i in 0..5 {
            s.add(i.to_string(), ("image/png", big.clone()));
            assert!(s.bytes <= MOST);
        }
        s.add("4".into(), ("image/png", Bytes::from_static(b"x")));
        assert!(s.bytes <= MOST);
    }
}

//! Text lists: what a number from the PLC means, such as a step or the reason of an interlock.
//!
//! A PLC sends a number. Looking up its text in the database for every line on every screen
//! costs a query and a round trip each, so nothing does that here. Every server keeps all texts
//! in memory and reads them again only after a change; a browser gets the lists once, in the
//! language of the user, and looks them up itself (`web/texts.js`).
//!
//! | Route                   | Role     | What                                                    |
//! |-------------------------|----------|---------------------------------------------------------|
//! | `GET /texts`            | engineer | The screen                                              |
//! | `GET /texts.js`         | viewer   | Looking up texts, for the process displays              |
//! | `GET /api/texts`        | viewer   | All lists in `?lang=`; `304` when the browser has them  |
//! | `GET /api/texts/lists`  | engineer | Names, sizes, languages and where they are used         |
//! | `GET /api/texts/list`   | engineer | `?name=`: one list in every language                    |
//! | `PUT /api/texts/list`   | engineer | Replace a list, or remove it when it is empty; audited  |
//! | `GET /api/texts/export` | engineer | All lists in every language, as a file                  |
//! | `POST /api/texts/import`| engineer | Several lists from a file; audited                      |
//!
//! The texts are in the table of [`crate::steptext`]: a list is a `scope`. So a list with the
//! name of a unit or a template has its step texts, and any other name is for attributes that
//! refer to it (`text_list` of `skipper_model::Attribute`).
//!
//! How a change reaches a screen: a trigger counts it, every server looks at the counter every
//! [`crate::users::REFRESH`], and tells its screens on the stream of the alarms, as for the theme.

use crate::api::{require, ApiState, Live};
use crate::auth::Role;
use crate::steptext::{self, Existing, PhaseView, StepText};
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use skipper_audit::{AuditEvent, Category};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, Mutex, RwLock};
use tokio_postgres::Client;
use tracing::warn;

type St = Arc<ApiState>;

const MAX_TEXT: usize = 200;
const MAX_NAME: usize = 100;
/// Texts in one list, all languages together.
const MAX_ROWS: usize = 50_000;
const BODY_LIMIT: usize = 32 * 1024 * 1024;

// --- in memory -----------------------------------------------------------------------------

/// All texts, as they were at change `number`.
#[derive(Default)]
pub struct Catalogue {
    /// `false`: there is no configuration database, or it was not reached yet.
    pub loaded: bool,
    number: i64,
    rows: Vec<StepText>,
    pub views: Vec<PhaseView>,
    /// The answer for a browser, per order of languages.
    ready: Mutex<HashMap<Vec<String>, Ready>>,
}

/// An answer and its mark: the same mark is the same content.
#[derive(Clone)]
struct Ready {
    tag: String,
    body: Bytes,
}

impl Catalogue {
    /// One text per list and number, see [`steptext::pick`].
    pub fn pick(&self, langs: &[String], any_language: bool) -> Vec<StepText> {
        steptext::pick(&self.rows, langs, any_language)
    }

    fn ready(&self, langs: Vec<String>) -> Ready {
        let mut ready = match self.ready.lock() {
            Ok(r) => r,
            Err(e) => e.into_inner(),
        };
        let made = |langs: &Vec<String>| {
            let mut lists: BTreeMap<String, BTreeMap<i32, String>> = BTreeMap::new();
            for t in self.pick(langs, true) {
                lists.entry(t.scope).or_default().insert(t.step_no, t.text);
            }
            let body = Bytes::from(json!({ "lists": lists }).to_string());
            let tag = Sha256::digest(&body)[..12]
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect();
            Ready { tag, body }
        };
        // Languages come from a browser: never keep more than a handful of answers.
        if ready.len() >= 16 && !ready.contains_key(&langs) {
            ready.clear();
        }
        let r = ready.entry(langs);
        r.or_insert_with_key(made).clone()
    }

    /// The text of one number, per language.
    pub fn of(&self, list: &str, number: i32) -> BTreeMap<String, String> {
        self.list(list)
            .iter()
            .filter(|t| t.step_no == number)
            .map(|t| (t.lang.clone(), t.text.clone()))
            .collect()
    }

    fn list(&self, name: &str) -> &[StepText] {
        let from = self.rows.partition_point(|t| t.scope.as_str() < name);
        let to = self.rows.partition_point(|t| t.scope.as_str() <= name);
        &self.rows[from..to]
    }
}

/// The texts in use on this server.
#[derive(Default)]
pub struct Current(RwLock<Arc<Catalogue>>);

impl Current {
    pub fn get(&self) -> Arc<Catalogue> {
        self.0.read().map(|c| c.clone()).unwrap_or_default()
    }
}

/// Read the texts when they changed since the last time, and tell the open screens.
async fn update(live: &Live, c: &Client) -> Result<(), tokio_postgres::Error> {
    let have = live.texts.get();
    if have.loaded && steptext::change(c).await? == have.number {
        return Ok(());
    }
    // The number and the texts from the same moment.
    c.batch_execute("BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .await?;
    let read = async {
        Ok::<_, tokio_postgres::Error>(Catalogue {
            loaded: true,
            number: steptext::change(c).await?,
            rows: steptext::read(c, None).await?,
            views: steptext::views(c).await?,
            ready: Mutex::default(),
        })
    }
    .await;
    c.batch_execute("ROLLBACK").await?;
    let new = read?;
    let number = new.number;
    if let Ok(mut t) = live.texts.0.write() {
        // A save and the clock can read at the same time; the newest stays.
        if t.loaded && t.number >= number {
            return Ok(());
        }
        *t = Arc::new(new);
    }
    let _ = live
        .alarm_feed
        .tx
        .send(json!({ "texts": number }).to_string().into());
    Ok(())
}

/// After a change on this server: use it at once. A failure is not one of the change itself;
/// the clock tries again.
pub async fn refresh(st: &ApiState, c: &Client) {
    if let Err(e) = update(&st.live, c).await {
        warn!(error = %e, "text lists not read after a change");
    }
}

pub fn spawn_refresh(st: St) {
    let Some(conn) = st.config_conn.clone() else {
        return;
    };
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(crate::users::REFRESH);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut client: Option<Client> = None;
        let mut warned = false;
        loop {
            tick.tick().await;
            let result = async {
                let c = match client.take().filter(|c| !c.is_closed()) {
                    Some(c) => c,
                    None => connect(&conn).await?,
                };
                update(&st.live, &c).await?;
                anyhow::Ok(c)
            }
            .await;
            match result {
                Ok(c) => {
                    client = Some(c);
                    warned = false;
                }
                Err(e) if !warned => {
                    warn!(error = %e, "text lists not read; the last known ones stay");
                    warned = true;
                }
                Err(_) => {}
            }
        }
    });
}

async fn connect(conn: &str) -> anyhow::Result<Client> {
    let mut c = skipper_historian::connect(conn).await?;
    steptext::migrate(&mut c).await?;
    Ok(c)
}

// --- in a file -----------------------------------------------------------------------------

/// Per language.
type Translated = BTreeMap<String, String>;

/// A list as it is in a file, in git and on the screen:
///
/// ```json
/// { "name": "Conditions", "texts": { "12": { "en": "Tank is empty", "nl": "Tank is leeg" } } }
/// ```
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TextList {
    pub name: String,
    pub texts: BTreeMap<i32, Translated>,
    /// For steps: the phase in the trend, such as heating.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub phases: BTreeMap<i32, Translated>,
}

fn tidy_texts(
    list: &str,
    texts: BTreeMap<i32, Translated>,
) -> Result<BTreeMap<i32, Translated>, String> {
    let mut out = BTreeMap::new();
    for (no, by_lang) in texts {
        let mut kept = Translated::new();
        for (lang, text) in by_lang {
            let l = skipper_core::i18n::normalize_lang(&lang)
                .ok_or_else(|| format!("{list} {no}: `{lang}` is not a language, such as en"))?;
            let text = text.trim();
            if text.chars().count() > MAX_TEXT {
                return Err(format!("{list} {no}: more than {MAX_TEXT} characters"));
            }
            if !text.is_empty() {
                kept.insert(l, text.to_string());
            }
        }
        if !kept.is_empty() {
            out.insert(no, kept);
        }
    }
    Ok(out)
}

impl TextList {
    /// Without empty texts and with languages written one way; or what is wrong with it.
    pub fn tidy(self) -> Result<TextList, String> {
        let name = self.name.trim().to_string();
        if name.is_empty() || name.chars().count() > MAX_NAME || name.chars().any(char::is_control)
        {
            return Err(format!(
                "a list needs a name of at most {MAX_NAME} characters"
            ));
        }
        let texts = tidy_texts(&name, self.texts)?;
        let phases = tidy_texts(&name, self.phases)?;
        for (no, by_lang) in &phases {
            for lang in by_lang.keys() {
                if !texts.get(no).is_some_and(|t| t.contains_key(lang)) {
                    return Err(format!("{name} {no}: a phase in {lang} without a text"));
                }
            }
        }
        if texts.values().map(BTreeMap::len).sum::<usize>() > MAX_ROWS {
            return Err(format!("{name}: more than {MAX_ROWS} texts"));
        }
        Ok(TextList {
            name,
            texts,
            phases,
        })
    }

    pub fn rows(&self) -> Vec<StepText> {
        let of = |no: &i32, by_lang: &Translated| {
            let phases = self.phases.get(no);
            by_lang
                .iter()
                .map(|(lang, text)| StepText {
                    scope: self.name.clone(),
                    step_no: *no,
                    lang: lang.clone(),
                    text: text.clone(),
                    phase: phases.and_then(|p| p.get(lang)).cloned(),
                    phase_key: None,
                })
                .collect::<Vec<_>>()
        };
        self.texts.iter().flat_map(|(no, t)| of(no, t)).collect()
    }

    fn from_rows(name: &str, rows: &[StepText]) -> TextList {
        let mut l = TextList {
            name: name.to_string(),
            ..Default::default()
        };
        for t in rows {
            let of = l.texts.entry(t.step_no).or_default();
            of.insert(t.lang.clone(), t.text.clone());
            if let Some(p) = &t.phase {
                let of = l.phases.entry(t.step_no).or_default();
                of.insert(t.lang.clone(), p.clone());
            }
        }
        l
    }
}

/// Every list in the database.
pub async fn all(c: &Client) -> Result<Vec<TextList>, tokio_postgres::Error> {
    Ok(steptext::read(c, None)
        .await?
        .chunk_by(|a, b| a.scope == b.scope)
        .map(|l| TextList::from_rows(&l[0].scope, l))
        .collect())
}

/// Save whole lists, together or not at all. Two people who save at the same time wait for
/// each other.
pub async fn save(
    c: &mut Client,
    lists: &[TextList],
    more: &[StepText],
    user: &str,
) -> Result<(), tokio_postgres::Error> {
    let tx = c.transaction().await?;
    tx.execute("SELECT number FROM step_text_change FOR UPDATE", &[])
        .await?;
    for l in lists {
        steptext::replace(&tx, &l.name, &l.rows(), user).await?;
    }
    if !more.is_empty() {
        steptext::put_all(&tx, more, Existing::Overwrite, user).await?;
    }
    tx.commit().await
}

// --- the routes ------------------------------------------------------------------------------

pub fn routes() -> Router<St> {
    Router::new()
        .route("/texts", get(page))
        .route("/texts.js", get(script))
        .route("/texts-file.js", get(file_script))
        .route("/api/texts", get(texts))
        .route("/api/texts/lists", get(lists))
        .route("/api/texts/list", get(list).put(put_list))
        .route("/api/texts/export", get(export))
        .route("/api/texts/import", post(import))
        .layer(DefaultBodyLimit::max(BODY_LIMIT))
}

async fn page(State(st): State<St>, headers: HeaderMap) -> Response {
    match require(&st, &headers, Role::Engineer) {
        Ok(_) => Html(include_str!("../web/texts.html")).into_response(),
        Err(r) => r,
    }
}

async fn script(State(st): State<St>, headers: HeaderMap) -> Response {
    if let Err(r) = require(&st, &headers, Role::Viewer) {
        return r;
    }
    let kind = "text/javascript; charset=utf-8";
    (
        [(header::CONTENT_TYPE, kind)],
        include_str!("../web/texts.js"),
    )
        .into_response()
}

async fn file_script(State(st): State<St>, headers: HeaderMap) -> Response {
    if let Err(r) = require(&st, &headers, Role::Engineer) {
        return r;
    }
    let kind = "text/javascript; charset=utf-8";
    (
        [(header::CONTENT_TYPE, kind)],
        include_str!("../web/texts-file.js"),
    )
        .into_response()
}

#[derive(Deserialize)]
struct LangQ {
    lang: Option<String>,
}

async fn texts(State(st): State<St>, headers: HeaderMap, Query(q): Query<LangQ>) -> Response {
    if let Err(r) = require(&st, &headers, Role::Viewer) {
        return r;
    }
    let all = st.live.texts.get();
    let r = all.ready(crate::trend::lang_order(&st, q.lang.as_deref()));
    // Weak: the answer goes out compressed or not.
    let tag = format!("W/\"{}\"", r.tag);
    let same = headers
        .get_all(header::IF_NONE_MATCH)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .any(|v| v.split(',').any(|t| t.trim() == tag));
    let head = [
        (header::ETAG, tag),
        (header::CACHE_CONTROL, "private, no-cache".to_string()),
        (header::CONTENT_TYPE, "application/json".to_string()),
    ];
    if same {
        return (StatusCode::NOT_MODIFIED, head).into_response();
    }
    (head, r.body).into_response()
}

fn bad(status: StatusCode, e: impl std::fmt::Display) -> Response {
    let e = Json(json!({ "errors": [e.to_string()] }));
    (status, e).into_response()
}

/// Which lists there are. `missing`: numbers that the PLC sends now and that have no text.
async fn lists(State(st): State<St>, headers: HeaderMap) -> Response {
    if let Err(r) = require(&st, &headers, Role::Engineer) {
        return r;
    }
    let all = st.live.texts.get();
    let (mut used, mut missing) = (
        BTreeMap::<String, usize>::new(),
        BTreeMap::<String, BTreeSet<i32>>::new(),
    );
    if let (Ok(tags), Ok(values)) = (st.live.tags.read(), st.live.values.read()) {
        for t in tags.values() {
            let Some(name) = &t.text_list else { continue };
            *used.entry(name.clone()).or_default() += 1;
            let now = values
                .get(t.name.as_str())
                .and_then(|s| number(s.value.as_ref()?));
            // 0 is no text: an interlock that is not in use, or no step.
            let Some(no) = now.filter(|n| *n != 0) else {
                continue;
            };
            let have = all.list(name).binary_search_by_key(&no, |x| x.step_no);
            if have.is_err() {
                missing.entry(name.clone()).or_default().insert(no);
            }
        }
    }
    let objects = st.live.objects.read();
    let (mut names, mut templates) = (BTreeSet::new(), BTreeSet::new());
    for o in objects.iter().flat_map(|o| o.iter()) {
        names.insert(o.name.as_str());
        templates.extend(o.templates.iter().map(String::as_str));
        templates.insert(o.template.as_str());
    }
    let mut out: BTreeMap<&str, Value> = BTreeMap::new();
    for l in all.rows.chunk_by(|a, b| a.scope == b.scope) {
        let mut langs: BTreeMap<&str, usize> = BTreeMap::new();
        for t in l {
            *langs.entry(&t.lang).or_default() += 1;
        }
        let numbers = l.chunk_by(|a, b| a.step_no == b.step_no).count();
        out.insert(
            &l[0].scope,
            json!({ "numbers": numbers, "langs": langs, "used": 0, "missing": [] }),
        );
    }
    let none = || json!({ "numbers": 0, "langs": {}, "used": 0, "missing": [] });
    for (name, n) in &used {
        out.entry(name).or_insert_with(none)["used"] = json!(n);
    }
    for (name, n) in &missing {
        out.entry(name).or_insert_with(none)["missing"] =
            json!(n.iter().take(100).collect::<Vec<_>>());
    }
    let out: Vec<Value> = out
        .into_iter()
        .map(|(name, mut v)| {
            v["name"] = json!(name);
            v["kind"] = json!(if name == "*" {
                "all"
            } else if templates.contains(name) {
                "template"
            } else if names.contains(name) {
                "object"
            } else {
                "list"
            });
            v
        })
        .collect();
    Json(json!({ "lists": out, "base": st.i18n.base_language(), "loaded": all.loaded }))
        .into_response()
}

/// A value as a number of a text; `None` for a fraction or something else.
#[allow(clippy::cast_possible_truncation)]
pub fn number(v: &skipper_core::Value) -> Option<i32> {
    let f = v.as_f64()?;
    (f.fract() == 0.0 && f.abs() < f64::from(i32::MAX)).then_some(f as i32)
}

#[derive(Deserialize)]
struct NameQ {
    name: String,
}

/// What the list was when somebody opened it, to see that nobody changed it since.
fn mark(l: &TextList) -> String {
    let text = serde_json::to_vec(l).unwrap_or_default();
    Sha256::digest(text)[..12]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

async fn list(State(st): State<St>, headers: HeaderMap, Query(q): Query<NameQ>) -> Response {
    if let Err(r) = require(&st, &headers, Role::Engineer) {
        return r;
    }
    let all = st.live.texts.get();
    let l = TextList::from_rows(&q.name, all.list(&q.name));
    Json(json!({ "list": l, "mark": mark(&l) })).into_response()
}

/// All lists in every language, as they can be imported and put in git.
async fn export(State(st): State<St>, headers: HeaderMap) -> Response {
    if let Err(r) = require(&st, &headers, Role::Engineer) {
        return r;
    }
    let all = st.live.texts.get();
    let lists: Vec<TextList> = (all.rows)
        .chunk_by(|a, b| a.scope == b.scope)
        .map(|l| TextList::from_rows(&l[0].scope, l))
        .collect();
    Json(json!({ "text_lists": lists })).into_response()
}

#[derive(Deserialize)]
struct PutReq {
    list: TextList,
    /// From `GET`; left out: save whatever it was.
    mark: Option<String>,
}

async fn put_list(State(st): State<St>, headers: HeaderMap, Json(req): Json<PutReq>) -> Response {
    let user = match require(&st, &headers, Role::Engineer) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let list = match req.list.tidy() {
        Ok(l) => l,
        Err(e) => return bad(StatusCode::UNPROCESSABLE_ENTITY, e),
    };
    let mut c = match crate::trend::config_client(&st).await {
        Ok(c) => c,
        Err(r) => return r,
    };
    let done = async {
        let old = steptext::read(&c, Some(&list.name)).await?;
        let old = TextList::from_rows(&list.name, &old);
        if req.mark.as_ref().is_some_and(|m| *m != mark(&old)) {
            return Ok(None);
        }
        save(&mut c, std::slice::from_ref(&list), &[], &user).await?;
        Ok::<_, tokio_postgres::Error>(Some(old))
    };
    let old = match done.await {
        Ok(Some(o)) => o,
        Ok(None) => {
            return bad(
                StatusCode::CONFLICT,
                "somebody else changed this list; open it again",
            )
        }
        Err(e) => return bad(StatusCode::INTERNAL_SERVER_ERROR, e),
    };
    refresh(&st, &c).await;
    record(&st, &user, "text_list", &old, &list).await;
    Json(json!({ "mark": mark(&list) })).into_response()
}

/// Only the numbers that differ: a list can have thousands.
async fn record(st: &ApiState, user: &str, action: &str, old: &TextList, new: &TextList) {
    let differ = |a: &TextList, b: &TextList| -> BTreeMap<i32, Value> {
        a.texts
            .iter()
            .filter(|(no, t)| b.texts.get(no) != Some(t) || a.phases.get(no) != b.phases.get(no))
            .take(200)
            .map(|(no, t)| (*no, json!({ "text": t, "phase": a.phases.get(no) })))
            .collect()
    };
    let (from, to) = (differ(old, new), differ(new, old));
    if from.is_empty() && to.is_empty() {
        return;
    }
    let e = AuditEvent::new(Category::Engineering, action, user)
        .object(new.name.clone())
        .change(Some(json!(from)), Some(json!(to)));
    st.audit.record(e).await;
}

#[derive(Deserialize)]
struct ImportReq {
    /// Each of them becomes exactly this.
    #[serde(default)]
    text_lists: Vec<TextList>,
    /// Added to what is there, as `skipper step7` and the AVEVA import make them.
    #[serde(default)]
    step_texts: Vec<StepText>,
}

async fn import(State(st): State<St>, headers: HeaderMap, Json(req): Json<ImportReq>) -> Response {
    let user = match require(&st, &headers, Role::Engineer) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let lists: Result<Vec<TextList>, String> =
        req.text_lists.into_iter().map(TextList::tidy).collect();
    let more = step_texts(req.step_texts, st.i18n.base_language());
    let (lists, more) = match (lists, more) {
        (Ok(l), Ok(m)) => (l, m),
        (Err(e), _) | (_, Err(e)) => return bad(StatusCode::UNPROCESSABLE_ENTITY, e),
    };
    let mut names: BTreeMap<&str, usize> = BTreeMap::new();
    for l in &lists {
        if names.insert(&l.name, l.texts.len()).is_some() {
            let e = format!("the list {} is in it twice", l.name);
            return bad(StatusCode::UNPROCESSABLE_ENTITY, e);
        }
    }
    for t in &more {
        *names.entry(&t.scope).or_default() += 1;
    }
    let mut c = match crate::trend::config_client(&st).await {
        Ok(c) => c,
        Err(r) => return r,
    };
    if let Err(e) = save(&mut c, &lists, &more, &user).await {
        return bad(StatusCode::INTERNAL_SERVER_ERROR, e);
    }
    refresh(&st, &c).await;
    let e = AuditEvent::new(Category::Engineering, "text_lists_imported", &user)
        .details(json!({ "lists": names.iter().take(500).collect::<BTreeMap<_, _>>() }));
    st.audit.record(e).await;
    let count = lists.iter().map(|l| l.texts.len()).sum::<usize>() + more.len();
    Json(json!({ "lists": names.len(), "texts": count })).into_response()
}

/// Texts one by one. The last one counts when a number is in it twice.
fn step_texts(texts: Vec<StepText>, base: &str) -> Result<Vec<StepText>, String> {
    let mut out: BTreeMap<(String, i32, String), StepText> = BTreeMap::new();
    for mut t in texts {
        let lang = if t.lang.trim().is_empty() {
            base
        } else {
            &t.lang
        };
        let one =
            |s: &str| BTreeMap::from([(t.step_no, Translated::from([(lang.into(), s.into())]))]);
        let phase = t.phase.as_deref().unwrap_or_default();
        let l = TextList {
            name: t.scope.clone(),
            texts: one(&t.text),
            phases: one(phase),
        };
        // An empty text says nothing; it does not take away one that is there.
        if let Some(row) = l.tidy()?.rows().pop() {
            t = row;
            out.insert((t.scope.clone(), t.step_no, t.lang.clone()), t);
        }
    }
    Ok(out.into_values().collect())
}

#[cfg(test)]
mod tests;

//! This environment linked to a git repository: see what differs, and pull it in.
//!
//! The link is a setting of the environment: any address with `https` or SSH, a branch and a
//! folder. [`git`] fetches it, [`content`] reads the files, [`compare`] finds the differences.
//! Nothing is ever written to the repository.
//!
//! Every environment can compare. Only a simulation can pull: what is in a repository was not
//! tried here yet, and must never reach a PLC by one wrong click. The kind of environment that
//! counts is the one that keeps the drivers away from the PLCs, not a name on the screen.
//!
//! Comparing and pulling can take minutes, so they run on their own; the screen asks how far
//! it is. There is one at a time, and the outcome is only kept in memory.
//!
//! | Route                             | Role     | What                                      |
//! |-----------------------------------|----------|-------------------------------------------|
//! | `GET /repository`                 | engineer | The screen                                |
//! | `GET /api/repository`             | engineer | The link, and how far the work is         |
//! | `PUT /api/repository`             | engineer | Link; audited                             |
//! | `DELETE /api/repository`          | engineer | Take the link away; audited               |
//! | `POST /api/repository/key`        | engineer | Make another SSH key; audited             |
//! | `POST /api/repository/compare`    | engineer | Fetch and compare                         |
//! | `GET /api/repository/differences` | engineer | Outcome of the last comparison            |
//! | `POST /api/repository/pull`       | engineer | Save what was chosen, and deploy; audited |

mod compare;
mod content;
mod git;
mod parallel;
#[cfg(test)]
mod tests;

use crate::api::{require, ApiState};
use crate::auth::Role;
use crate::config::Config;
use anyhow::Context;
use axum::extract::{DefaultBodyLimit, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use compare::{Item, State as Difference};
use content::{Hashes, Key, Kind, There};
use futures_util::stream::{self, StreamExt, TryStreamExt};
use git::{Access, Commit, Failure, Git};
use serde::{Deserialize, Serialize};
use serde_json::json;
use skipper_audit::{AuditEvent, Category};
use skipper_config::checkout::Need;
use skipper_config::{Changes, ConfigError, ConfigStore};
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use tokio_postgres::Client;

type St = Arc<ApiState>;

const MIGRATIONS: &[(i32, &str)] = &[(
    1,
    r#"
    CREATE TABLE repository_link (
        only_row    boolean PRIMARY KEY DEFAULT true CHECK (only_row),
        url         text NOT NULL,
        branch      text NOT NULL,
        folder      text NOT NULL,
        username    text NOT NULL,
        password    text NOT NULL,
        private_key text NOT NULL,
        public_key  text NOT NULL,
        changed_at  timestamptz NOT NULL DEFAULT now(),
        changed_by  text NOT NULL
    );
    COMMENT ON TABLE repository_link IS 'Git repository that this environment is linked to. The password and the private key are encrypted with a key that is on the servers';
    CREATE TABLE repository_known (
        kind text NOT NULL,
        name text NOT NULL,
        hash text NOT NULL,
        PRIMARY KEY (kind, name)
    );
    COMMENT ON TABLE repository_known IS 'Content of every object and display when the repository and this environment were last the same';
    "#,
)];

/// Selecting everything of a large plant is a long list of names.
const BODY_LIMIT: usize = 32 * 1024 * 1024;
const KEY_PLACE: &str = "repository_key";

pub struct Repository {
    dir: PathBuf,
    work: Mutex<Work>,
}

#[derive(Default)]
struct Work {
    running: Option<Running>,
    failure: Option<Failure>,
    pulled: Option<Pulled>,
    result: Option<Arc<Comparison>>,
    /// Goes up when a job ends, so that the screen knows that there is something new.
    number: u64,
}

#[derive(Clone, Serialize)]
struct Running {
    step: &'static str,
    done: usize,
    total: usize,
}

#[derive(Clone, Serialize)]
struct Pulled {
    saved: usize,
    displays: usize,
    /// Text lists.
    texts: usize,
    removed: usize,
    deployed: bool,
}

#[derive(Serialize)]
struct Comparison {
    commit: Commit,
    #[serde(skip)]
    folder: String,
    at: chrono::DateTime<chrono::Utc>,
    same: usize,
    items: Vec<Item>,
    /// Why saving everything at once would be refused.
    problems: Vec<String>,
    other_files: Vec<String>,
    io_points: usize,
}

impl Repository {
    pub fn new(cfg: &Config) -> Repository {
        // Next to the spool: every environment has its own folder there.
        let spool = cfg.storage.spool_dir.as_deref().and_then(Path::parent);
        Repository::at(
            &spool
                .unwrap_or(Path::new("/var/lib/skipper"))
                .join("repository"),
        )
    }

    pub fn at(dir: &Path) -> Repository {
        Repository {
            dir: dir.to_path_buf(),
            work: Mutex::default(),
        }
    }

    fn work(&self) -> MutexGuard<'_, Work> {
        self.work.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn step(&self, step: &'static str, done: usize, total: usize) {
        if let Some(r) = &mut self.work().running {
            *r = Running { step, done, total };
        }
    }

    fn git(&self) -> Git {
        Git::new(&self.dir)
    }
}

/// One job at a time, from here until it is dropped, also when it panics.
struct Job(St);

impl Job {
    fn start(st: &St) -> Result<Job, Response> {
        let mut w = st.repository.work();
        if w.running.is_some() {
            return Err(refuse(
                StatusCode::CONFLICT,
                "busy",
                "already comparing or pulling",
            ));
        }
        w.running = Some(Running {
            step: "fetch",
            done: 0,
            total: 0,
        });
        w.failure = None;
        w.pulled = None;
        Ok(Job(st.clone()))
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        let mut w = self.0.repository.work();
        w.running = None;
        w.number += 1;
    }
}

// --- the link ----------------------------------------------------------------------------

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Settings {
    url: String,
    #[serde(default)]
    branch: String,
    #[serde(default)]
    folder: String,
    /// For `https`; empty is fine with a token.
    #[serde(default)]
    user: String,
}

struct Link {
    settings: Settings,
    password: String,
    private_key: String,
    public_key: String,
}

impl Settings {
    fn tidy(mut self) -> Settings {
        for s in [&mut self.url, &mut self.branch, &mut self.user] {
            *s = s.trim().to_string();
        }
        self.folder = self.folder.trim().trim_matches('/').to_string();
        self
    }

    /// `https` or `ssh`, or the code of what is wrong.
    fn check(&self) -> Result<&'static str, &'static str> {
        let kind = git::check_url(&self.url)?;
        if !git::check_branch(&self.branch) {
            return Err("branch_name");
        }
        if !git::check_folder(&self.folder) {
            return Err("folder_name");
        }
        Ok(kind)
    }

    /// Where the password belongs, for [`crate::secrets`]: it is never sent to another server.
    fn place(&self) -> String {
        let host = self.url.trim_start_matches("https://").split('/').next();
        format!("repository:{}:{}", host.unwrap_or_default(), self.user)
    }
}

pub async fn migrate(c: &mut Client) -> Result<(), tokio_postgres::Error> {
    crate::trendlib::migrate(c, "repository", 7_202_692, MIGRATIONS).await
}

async fn database(st: &ApiState) -> anyhow::Result<Client> {
    let conn = st.config_conn.as_ref();
    let conn = conn.context("no configuration database ([config_db])")?;
    let mut c = skipper_historian::connect(conn).await?;
    migrate(&mut c).await?;
    Ok(c)
}

async fn link(c: &Client) -> Result<Option<Link>, tokio_postgres::Error> {
    let sql = "SELECT url, branch, folder, username, password, private_key, public_key FROM repository_link";
    Ok(c.query_opt(sql, &[]).await?.map(|r| Link {
        settings: Settings {
            url: r.get(0),
            branch: r.get(1),
            folder: r.get(2),
            user: r.get(3),
        },
        password: r.get(4),
        private_key: r.get(5),
        public_key: r.get(6),
    }))
}

fn refuse(status: StatusCode, code: &'static str, error: impl ToString) -> Response {
    (status, Json(Failure::new(code, error))).into_response()
}

fn no_database(e: impl std::fmt::Display) -> Response {
    refuse(
        StatusCode::SERVICE_UNAVAILABLE,
        "database",
        format!("{e:#}"),
    )
}

pub fn routes() -> Router<St> {
    Router::new()
        .route("/repository", get(page))
        .route("/api/repository", get(show).put(save).delete(unlink))
        .route("/api/repository/key", post(key))
        .route("/api/repository/compare", post(start_compare))
        .route("/api/repository/differences", get(differences))
        .route("/api/repository/pull", post(start_pull))
        .layer(DefaultBodyLimit::max(BODY_LIMIT))
}

async fn page(State(st): State<St>, headers: HeaderMap) -> Response {
    match require(&st, &headers, Role::Engineer) {
        Ok(_) => Html(include_str!("../web/repository.html")).into_response(),
        Err(r) => r,
    }
}

async fn show(State(st): State<St>, headers: HeaderMap) -> Response {
    if let Err(r) = require(&st, &headers, Role::Engineer) {
        return r;
    }
    let link = match async { anyhow::Ok(link(&database(&st).await?).await?) }.await {
        Ok(l) => l,
        Err(e) => return no_database(e),
    };
    let link = link.map(|l| {
        let mut secrets = [&l.password, &l.private_key].into_iter();
        let readable = secrets.any(|s| !s.is_empty() && !crate::secrets::is_encrypted(s));
        json!({
            "settings": l.settings,
            "has_password": !l.password.is_empty(),
            "public_key": l.public_key,
            "readable": readable,
        })
    });
    let w = st.repository.work();
    Json(json!({
        "link": link,
        "environment": st.environments.name(),
        "simulation": st.environments.simulation(),
        "running": w.running,
        "failure": w.failure,
        "pulled": w.pulled,
        "compared": w.result.is_some(),
        "number": w.number,
    }))
    .into_response()
}

#[derive(Deserialize)]
struct LinkReq {
    settings: Settings,
    /// Left out: the password that is stored.
    password: Option<String>,
}

async fn save(State(st): State<St>, headers: HeaderMap, Json(req): Json<LinkReq>) -> Response {
    let user = match require(&st, &headers, Role::Engineer) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let s = req.settings.tidy();
    let kind = match s.check() {
        Ok(k) => k,
        Err(code) => return refuse(StatusCode::BAD_REQUEST, code, "this cannot be used"),
    };
    let _job = match Job::start(&st) {
        Ok(j) => j,
        Err(r) => return r,
    };
    let mut c = match database(&st).await {
        Ok(c) => c,
        Err(e) => return no_database(e),
    };
    let old = match link(&c).await {
        Ok(l) => l,
        Err(e) => return no_database(e),
    };
    let typed = req.password.filter(|p| !p.is_empty() && kind == "https");
    let password = match (&typed, &old) {
        (Some(p), _) => match st.secrets.close(&s.place(), p) {
            Ok(p) => p,
            Err(e) => return refuse(StatusCode::INTERNAL_SERVER_ERROR, "password", e),
        },
        (None, Some(o)) if kind == "https" && !o.password.is_empty() => {
            if o.settings.place() != s.place() {
                let e = "give the password for this server and user";
                return refuse(StatusCode::BAD_REQUEST, "password_again", e);
            }
            o.password.clone()
        }
        _ => String::new(),
    };
    let had = old.as_ref().filter(|o| !o.private_key.is_empty());
    let (private, public) = match had {
        Some(o) => (o.private_key.clone(), o.public_key.clone()),
        None if kind == "ssh" => match make_key(&st).await {
            Ok(k) => k,
            Err(r) => return r,
        },
        None => Default::default(),
    };
    // Another place in git: what was the same there says nothing about this one.
    let other = old.as_ref().is_none_or(|o| {
        let place = |s: &Settings| (s.url.clone(), s.branch.clone(), s.folder.clone());
        place(&o.settings) != place(&s)
    });
    let stored = async {
        let tx = c.transaction().await?;
        tx.execute(
            "INSERT INTO repository_link (url, branch, folder, username, password, private_key, public_key, changed_by)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
             ON CONFLICT (only_row) DO UPDATE SET url = $1, branch = $2, folder = $3, username = $4,
                password = $5, private_key = $6, public_key = $7, changed_by = $8, changed_at = now()",
            &[&s.url, &s.branch, &s.folder, &s.user, &password, &private, &public, &user],
        )
        .await?;
        if other {
            tx.execute("DELETE FROM repository_known", &[]).await?;
        }
        tx.commit().await
    };
    if let Err(e) = stored.await {
        return no_database(e);
    }
    st.repository.git().forget().await;
    st.repository.work().result = None;
    let e = AuditEvent::new(Category::Engineering, "repository_linked", user)
        .change(old.map(|o| json!(o.settings)), Some(json!(s)))
        .details(json!({ "password_changed": typed.is_some() }));
    st.audit.record(e).await;
    Json(json!({ "ok": true })).into_response()
}

/// (private, encrypted; public)
async fn make_key(st: &ApiState) -> Result<(String, String), Response> {
    let made = git::new_key(&st.repository.dir, "skipper").await;
    let internal = StatusCode::INTERNAL_SERVER_ERROR;
    let (private, public) = made.map_err(|f| (internal, Json(f)).into_response())?;
    let closed = st.secrets.close(KEY_PLACE, &private);
    Ok((closed.map_err(|e| refuse(internal, "password", e))?, public))
}

async fn key(State(st): State<St>, headers: HeaderMap) -> Response {
    let user = match require(&st, &headers, Role::Engineer) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let (private, public) = match make_key(&st).await {
        Ok(k) => k,
        Err(r) => return r,
    };
    let done = async {
        let sql = "UPDATE repository_link SET private_key = $1, public_key = $2, changed_by = $3, changed_at = now()";
        let c = database(&st).await?;
        anyhow::Ok(c.execute(sql, &[&private, &public, &user]).await?)
    };
    match done.await {
        Ok(0) => return refuse(StatusCode::CONFLICT, "no_link", "there is no link"),
        Ok(_) => {}
        Err(e) => return no_database(e),
    }
    let e = AuditEvent::new(Category::Engineering, "repository_key", user)
        .details(json!({ "public_key": public }));
    st.audit.record(e).await;
    Json(json!({ "public_key": public })).into_response()
}

async fn unlink(State(st): State<St>, headers: HeaderMap) -> Response {
    let user = match require(&st, &headers, Role::Engineer) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let _job = match Job::start(&st) {
        Ok(j) => j,
        Err(r) => return r,
    };
    let done = async {
        let c = database(&st).await?;
        let old = link(&c).await?;
        c.batch_execute("BEGIN; DELETE FROM repository_link; DELETE FROM repository_known; COMMIT")
            .await?;
        anyhow::Ok(old)
    };
    let old = match done.await {
        Ok(o) => o,
        Err(e) => return no_database(e),
    };
    st.repository.git().forget().await;
    st.repository.work().result = None;
    let e = AuditEvent::new(Category::Engineering, "repository_unlinked", user)
        .change(old.map(|o| json!(o.settings)), None);
    st.audit.record(e).await;
    Json(json!({ "ok": true })).into_response()
}

// --- comparing -----------------------------------------------------------------------------

fn db(e: impl std::fmt::Display) -> Failure {
    Failure::new("database", format!("{e:#}"))
}

fn store(st: &ApiState) -> Result<Arc<ConfigStore>, Failure> {
    let s = st.config.clone();
    s.ok_or_else(|| Failure::new("database", "no configuration database ([config_db])"))
}

async fn start_compare(State(st): State<St>, headers: HeaderMap) -> Response {
    if let Err(r) = require(&st, &headers, Role::Engineer) {
        return r;
    }
    let job = match Job::start(&st) {
        Ok(j) => j,
        Err(r) => return r,
    };
    tokio::spawn(async move {
        let outcome = fetch_and_compare(&job.0).await;
        let mut w = job.0.repository.work();
        match outcome {
            Ok(c) => w.result = Some(Arc::new(c)),
            Err(f) => w.failure = Some(f),
        }
    });
    StatusCode::ACCEPTED.into_response()
}

async fn fetch_and_compare(st: &ApiState) -> Result<Comparison, Failure> {
    let c = database(st).await.map_err(db)?;
    let l = link(&c).await.map_err(db)?;
    let l = l.ok_or_else(|| Failure::new("no_link", "there is no link"))?;
    let ssh = l.settings.check() == Ok("ssh");
    let open = |place: &str, s: &str| {
        let s = st.secrets.open(place, s);
        s.map_err(|e| Failure::new("password", format!("{e:#}")))
    };
    let access = Access {
        url: l.settings.url.clone(),
        branch: l.settings.branch.clone(),
        user: l.settings.user.clone(),
        password: if ssh {
            String::new()
        } else {
            open(&l.settings.place(), &l.password)?
        },
        private_key: if ssh {
            open(KEY_PLACE, &l.private_key)?
        } else {
            String::new()
        },
    };
    let commit = st.repository.git().fetch(&access).await?;
    let there = read(&st.repository, &commit, &l.settings.folder).await?;
    compare_with(st, &c, commit, l.settings.folder, there).await
}

async fn read(repo: &Repository, commit: &Commit, folder: &str) -> Result<There, Failure> {
    repo.step("read", 0, 0);
    There::read(&repo.git(), &commit.id, folder, |n, all| {
        repo.step("read", n, all);
    })
    .await
}

/// What this environment has: the newest version of everything, also when it is not released.
async fn here(
    st: &ApiState,
    c: &Client,
) -> Result<(skipper_model::deploy::Model, Hashes), Failure> {
    let model = store(st)?.configured().await.map_err(db)?;
    let (model, mut hashes) = parallel::compute(move || {
        let hashes = content::hashes_of(&model);
        (model, hashes)
    })
    .await?;
    // Makes the tables when nobody opened a display yet.
    let mut hmi = skipper_historian::connect(st.config_conn.as_deref().unwrap_or_default())
        .await
        .map_err(db)?;
    crate::hmi::migrate(&mut hmi).await.map_err(db)?;
    let newest = c
        .query(
            "SELECT DISTINCT ON (kind, name) kind, name, major, minor, patch FROM hmi_doc
             ORDER BY kind, name, major DESC, minor DESC, patch DESC",
            &[],
        )
        .await
        .map_err(db)?;
    // A few at a time: together they can be hundreds of megabytes.
    let one = c
        .prepare(
            "SELECT doc FROM hmi_doc
              WHERE kind = $1 AND name = $2 AND major = $3 AND minor = $4 AND patch = $5",
        )
        .await
        .map_err(db)?;
    let one = &one;
    let mut documents = stream::iter(newest)
        .map(|r| async move {
            let (kind, name): (String, String) = (r.get(0), r.get(1));
            let v: [i32; 3] = [r.get(2), r.get(3), r.get(4)];
            let doc = c
                .query_opt(one, &[&kind, &name, &v[0], &v[1], &v[2]])
                .await
                .map_err(db)?;
            let (Some(kind), Some(doc)) = (Kind::parse(&kind), doc) else {
                return Ok(None);
            };
            let hash = parallel::compute(move || content::hash(&doc.get(0))).await?;
            Ok::<_, Failure>(Some(((kind, name), hash)))
        })
        .buffer_unordered(parallel::width());
    while let Some(d) = documents.try_next().await? {
        hashes.extend(d);
    }
    let lists = crate::trend::config_client(st).await;
    let lists = lists.map_err(|_| Failure::new("database", "the text lists cannot be read"))?;
    for l in crate::texts::all(&lists).await.map_err(db)? {
        hashes.insert((Kind::TextList, l.name.clone()), content::hash_list(&l));
    }
    Ok((model, hashes))
}

async fn compare_with(
    st: &ApiState,
    c: &Client,
    commit: Commit,
    folder: String,
    there: There,
) -> Result<Comparison, Failure> {
    let repo = &st.repository;
    if there.hashes.is_empty() {
        let e = format!("{} other JSON files", there.other.len());
        return Err(Failure::new("nothing", e));
    }
    repo.step("compare", 0, 0);
    let (model, now) = here(st, c).await?;
    let known: HashMap<Key, String> = c
        .query("SELECT kind, name, hash FROM repository_known", &[])
        .await
        .map_err(db)?
        .iter()
        .filter_map(|r| Some(((Kind::parse(r.get(0))?, r.get(1)), r.get(2))))
        .collect();
    let (mut items, mut same) = compare::compare(&there.hashes, &now, &known);
    let store = store(st)?;
    let differs =
        |k: Kind, n: &String| there.hashes.get(&(k, n.clone())) != now.get(&(k, n.clone()));
    let mut changes = Changes::default();
    let m = &there.model;
    changes.templates = pick(&m.templates, |t| differs(Kind::Template, &t.name));
    changes.instances = pick(&m.instances, |i| differs(Kind::Instance, &i.name));
    changes.devices = devices(&m.devices, &model.devices, |n| differs(Kind::Device, n));
    let mut problems = Vec::new();
    // Checking the whole plant takes seconds, and says nothing when nothing differs.
    let nothing =
        changes.templates.is_empty() && changes.instances.is_empty() && changes.devices.is_empty();
    let preview = match nothing {
        true => Ok(Vec::new()),
        false => store.preview(&changes).await,
    };
    match preview {
        Ok(saved) => {
            let mut details: HashMap<Key, Vec<String>> = saved
                .into_iter()
                .filter_map(|s| Some(((Kind::parse(s.kind.as_str())?, s.name), s.details)))
                .collect();
            items.retain_mut(|i| {
                let both = !matches!(
                    i.state,
                    Difference::New
                        | Difference::DeletedHere
                        | Difference::Removed
                        | Difference::OnlyHere
                );
                let key = (i.kind, i.name.clone());
                match details.remove(&key) {
                    Some(d) if both => i.details = d.into_iter().take(8).collect(),
                    // Written in another way, but a save would change nothing.
                    None if both && i.kind.is_object() => {
                        same.extend(there.hashes.get(&key).map(|h| (key, h.clone())));
                        return false;
                    }
                    _ => {}
                }
                true
            });
        }
        Err(ConfigError::Invalid(e)) => {
            problems = e.iter().take(50).map(ToString::to_string).collect();
        }
        Err(e) => return Err(db(e)),
    }
    compare::paths(&mut items, &there.model, &model);
    let users: HashMap<Key, String> = store
        .checkouts()
        .await
        .map_err(db)?
        .into_iter()
        .filter_map(|o| {
            Some((
                (Kind::parse(o.object.kind.as_str())?, o.object.name),
                o.user,
            ))
        })
        .collect();
    for i in &mut items {
        i.user = users.get(&(i.kind, i.name.clone())).cloned();
    }
    remember(c, &same).await.map_err(db)?;
    let mut other_files = there.other;
    other_files.truncate(100);
    Ok(Comparison {
        commit,
        folder,
        at: chrono::Utc::now(),
        same: same.len(),
        items,
        problems,
        other_files,
        io_points: there.io_points,
    })
}

async fn remember(c: &Client, same: &Hashes) -> Result<(), tokio_postgres::Error> {
    let (mut kinds, mut names, mut hashes) = (Vec::new(), Vec::new(), Vec::new());
    for ((k, n), h) in same {
        kinds.push(k.as_str());
        names.push(n.as_str());
        hashes.push(h.as_str());
    }
    c.execute(
        "INSERT INTO repository_known AS k (kind, name, hash)
         SELECT * FROM unnest($1::text[], $2::text[], $3::text[])
         ON CONFLICT (kind, name) DO UPDATE SET hash = EXCLUDED.hash WHERE k.hash <> EXCLUDED.hash",
        &[&kinds, &names, &hashes],
    )
    .await?;
    Ok(())
}

fn pick<T: Clone>(all: &[T], want: impl Fn(&T) -> bool) -> Vec<T> {
    all.iter().filter(|x| want(x)).cloned().collect()
}

fn devices(
    there: &[skipper_model::Device],
    here: &[skipper_model::Device],
    want: impl Fn(&String) -> bool,
) -> Vec<skipper_model::Device> {
    there
        .iter()
        .filter(|d| want(&d.name))
        .map(|d| content::keep_passwords(d, here.iter().find(|o| o.name == d.name)))
        .collect()
}

async fn differences(State(st): State<St>, headers: HeaderMap) -> Response {
    if let Err(r) = require(&st, &headers, Role::Engineer) {
        return r;
    }
    let result = st.repository.work().result.clone();
    match result {
        Some(r) => Json(&*r).into_response(),
        None => refuse(StatusCode::NOT_FOUND, "compare_first", "compare first"),
    }
}

// --- pulling ---------------------------------------------------------------------------------

#[derive(Deserialize)]
struct PullReq {
    /// The commit on the screen: nobody pulls something else than what they saw.
    commit: String,
    items: Vec<Key>,
    #[serde(default)]
    deploy: bool,
}

async fn start_pull(
    State(st): State<St>,
    headers: HeaderMap,
    Json(req): Json<PullReq>,
) -> Response {
    let user = match require(&st, &headers, Role::Engineer) {
        Ok(u) => u,
        Err(r) => return r,
    };
    if !st.environments.simulation() {
        let e = "pulling is only possible in a simulation environment";
        return refuse(StatusCode::FORBIDDEN, "not_simulation", e);
    }
    let seen = st.repository.work().result.clone();
    let Some(seen) = seen.filter(|r| r.commit.id == req.commit) else {
        return refuse(StatusCode::CONFLICT, "compare_first", "compare first");
    };
    let wanted: BTreeSet<Key> = req.items.into_iter().collect();
    let may =
        |i: &&Item| i.state != Difference::OnlyHere && wanted.contains(&(i.kind, i.name.clone()));
    if wanted.is_empty() || seen.items.iter().filter(may).count() != wanted.len() {
        return refuse(
            StatusCode::BAD_REQUEST,
            "choice",
            "choose from the differences",
        );
    }
    let job = match Job::start(&st) {
        Ok(j) => j,
        Err(r) => return r,
    };
    tokio::spawn(async move {
        let st = &job.0;
        // Read once, also for the comparison afterwards.
        let there = read(&st.repository, &seen.commit, &seen.folder).await;
        let (there, outcome) = match there {
            Ok(t) => {
                let done = pull(st, &user, &seen, &t, wanted, req.deploy).await;
                (Ok(t), done)
            }
            Err(f) => (Err(f.clone()), Err(f)),
        };
        let mut e = AuditEvent::new(Category::Engineering, "repository_pulled", user)
            .object(seen.commit.id.clone())
            .details(json!({ "title": seen.commit.title, "done": outcome.as_ref().ok() }));
        if let Err(f) = &outcome {
            e = e.failed(f.errors.join("; "));
        }
        st.audit.record(e).await;
        // Also after a failure: a part may have been saved.
        let again = async {
            let c = database(st).await.map_err(db)?;
            compare_with(st, &c, seen.commit.clone(), seen.folder.clone(), there?).await
        };
        let again = again.await;
        let mut w = st.repository.work();
        match outcome {
            Ok(p) => w.pulled = Some(p),
            Err(f) => w.failure = Some(f),
        }
        w.result = match again {
            Ok(c) => Some(Arc::new(c)),
            Err(f) => {
                w.failure.get_or_insert(f);
                None
            }
        };
    });
    StatusCode::ACCEPTED.into_response()
}

async fn pull(
    st: &ApiState,
    user: &str,
    seen: &Comparison,
    there: &There,
    wanted: BTreeSet<Key>,
    deploy: bool,
) -> Result<Pulled, Failure> {
    let (repo, git, store) = (&st.repository, st.repository.git(), store(st)?);
    let c = database(st).await.map_err(db)?;
    let (model, now) = here(st, &c).await?;
    let chosen: Vec<&Item> = seen
        .items
        .iter()
        .filter(|i| wanted.contains(&(i.kind, i.name.clone())))
        .collect();
    let moved: Vec<String> = chosen
        .iter()
        .filter(|i| now.get(&(i.kind, i.name.clone())) != i.here.as_ref())
        .take(50)
        .map(|i| i.name.clone())
        .collect();
    if !moved.is_empty() {
        return Err(Failure {
            code: "moved",
            errors: moved,
        });
    }
    let (gone, take): (BTreeSet<Key>, BTreeSet<Key>) = wanted
        .into_iter()
        .partition(|k| !there.hashes.contains_key(k));
    let mut symbols = HashMap::new();
    let displays: Vec<Key> = take
        .iter()
        .filter(|k| k.0 == Kind::Display)
        .cloned()
        .collect();
    let mut used = stream::iter(displays)
        .map(|key| {
            let git = &git;
            async move {
                let doc = there.document(git, &key).await?;
                let used = compare::symbols_in(crate::hmi::DocKind::Display, &doc);
                Ok::<_, Failure>((key, used))
            }
        })
        .buffer_unordered(parallel::width());
    while let Some((key, names)) = used.try_next().await? {
        symbols.insert(key, names);
    }
    drop(used);
    let take = compare::with_needs(&take, there, &now, &symbols);

    let has = |set: &BTreeSet<Key>, k: Kind, n: &String| set.contains(&(k, n.clone()));
    let names = |k: Kind| -> Vec<String> {
        let of = gone.iter().filter(|g| g.0 == k);
        of.map(|g| g.1.clone()).collect()
    };
    let m = &there.model;
    let changes = Changes {
        templates: pick(&m.templates, |t| has(&take, Kind::Template, &t.name)),
        instances: pick(&m.instances, |i| has(&take, Kind::Instance, &i.name)),
        devices: devices(&m.devices, &model.devices, |n| has(&take, Kind::Device, n)),
        delete_instances: names(Kind::Instance),
        delete_templates: names(Kind::Template),
        delete_devices: names(Kind::Device),
        ..Default::default()
    };
    let objects = take.iter().chain(&gone).filter(|k| k.0.is_object());
    let objects = objects.count();
    let id = seen.commit.id.get(..8).unwrap_or(&seen.commit.id);
    let comment = format!("Git {id}: {}", seen.commit.title);
    let mut done = Pulled {
        saved: 0,
        displays: 0,
        texts: 0,
        removed: 0,
        deployed: false,
    };
    if objects > 0 {
        repo.step("objects", 0, objects);
        let saved = crate::eng::save_changes(st, &store, user, changes, Some(&comment), Need::Free);
        let saved = match saved.await {
            Ok(s) => s,
            Err(r) => return Err(failed("save", r).await),
        };
        done.removed = saved.iter().filter(|s| s.deleted).count();
        done.saved = saved.len() - done.removed;
    }
    // A list that is gone from git becomes empty here.
    let lists: Vec<crate::texts::TextList> = (take.iter().chain(&gone))
        .filter(|k| k.0 == Kind::TextList)
        .map(|k| match there.text_lists.get(&k.1) {
            Some(l) => l.clone(),
            None => crate::texts::TextList {
                name: k.1.clone(),
                ..Default::default()
            },
        })
        .collect();
    if !lists.is_empty() {
        repo.step("texts", 0, 0);
        let c = crate::trend::config_client(st).await;
        let mut c = c.map_err(|_| Failure::new("database", "the text lists cannot be saved"))?;
        crate::texts::save(&mut c, &lists, &[], user)
            .await
            .map_err(db)?;
        crate::texts::refresh(st, &c).await;
        done.texts = lists.len();
    }
    let documents: Vec<(&Key, crate::hmi::DocKind)> =
        take.iter().filter_map(|k| Some((k, k.0.doc()?))).collect();
    let ready = AtomicUsize::new(0);
    repo.step("displays", 0, documents.len());
    // Several at once, but first all symbols and only then the displays that use them.
    for same_kind in documents.chunk_by(|a, b| a.0 .0 == b.0 .0) {
        let (git, comment, ready, total) = (&git, &comment, &ready, documents.len());
        let mut work = Vec::with_capacity(same_kind.len());
        for (key, kind) in same_kind {
            work.push(async move {
                let req = crate::hmi::SaveReq {
                    kind: *kind,
                    name: key.1.clone(),
                    doc: there.document(git, key).await?,
                    comment: Some(comment.clone()),
                    release: true,
                };
                let r = crate::hmi::save_doc(st, user, req).await;
                if !r.status().is_success() {
                    return Err(named(&key.1, failed("save", r).await));
                }
                let n = ready.fetch_add(1, Ordering::Relaxed) + 1;
                repo.step("displays", n, total);
                Ok(())
            });
        }
        parallel::each(work).await?;
    }
    done.displays = documents.len();
    for key in &gone {
        if let Some(kind) = key.0.doc() {
            let r = crate::hmi_manage::remove_doc(st, user, kind, key.1.clone()).await;
            if !r.status().is_success() {
                return Err(named(&key.1, failed("save", r).await));
            }
            done.removed += 1;
        }
    }
    // What was removed on purpose is not something that used to be here any more.
    let (kinds, names): (Vec<&str>, Vec<&str>) =
        gone.iter().map(|k| (k.0.as_str(), k.1.as_str())).unzip();
    c.execute(
        "DELETE FROM repository_known k USING unnest($1::text[], $2::text[]) AS g(kind, name)
          WHERE k.kind = g.kind AND k.name = g.name",
        &[&kinds, &names],
    )
    .await
    .map_err(db)?;
    if deploy && objects > 0 {
        repo.step("deploy", 0, 0);
        let node = &st.deploy_node;
        crate::eng::deploy_all(st, &store, user, node, Some(&comment), None)
            .await
            .map_err(|e| Failure::new("deploy", e))?;
        done.deployed = true;
    }
    Ok(done)
}

fn named(name: &str, mut f: Failure) -> Failure {
    f.errors
        .iter_mut()
        .for_each(|e| *e = format!("{name}: {e}"));
    f
}

/// The errors in an answer that was meant for a screen.
async fn failed(code: &'static str, r: Response) -> Failure {
    let bytes = axum::body::to_bytes(r.into_body(), 4 << 20).await;
    let text = String::from_utf8_lossy(&bytes.unwrap_or_default()).into_owned();
    let v: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
    let list = v["errors"].as_array().map(|l| {
        let l = l.iter().filter_map(|e| e.as_str());
        l.take(50).map(String::from).collect::<Vec<_>>()
    });
    let one = || v["error"].as_str().map(|e| vec![e.to_string()]);
    Failure {
        code,
        errors: list.or_else(one).unwrap_or_else(|| vec![text.clone()]),
    }
}

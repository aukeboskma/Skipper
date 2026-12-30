//! From a real repository to a real database.

use super::*;
use crate::test_support::{body, headers, state};
use axum::body::Body;
use axum::extract::Request;
use serde_json::Value;
use tower::ServiceExt;

fn git(dir: &Path, args: &[&str]) {
    let mut c = std::process::Command::new("git");
    c.current_dir(dir)
        .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"]);
    let out = c.args(args).output().expect("git");
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn commit(dir: &Path, title: &str, files: &[(&str, Value)]) {
    for (path, v) in files {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().expect("parent")).expect("folder");
        std::fs::write(path, v.to_string()).expect("file");
    }
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-q", "-m", title]);
}

fn template(more: &[&str]) -> Value {
    let attribute = |n: &str| json!({"name": n, "data_type": "REAL", "io": "DB{db}.DBD0"});
    let mut list = vec![attribute("Level")];
    list.extend(more.iter().map(|n| attribute(n)));
    json!({
        "templates": [
            {"name": "Area", "version": "1.0.0", "level": "area", "attributes": []},
            {"name": "Tank", "version": "1.0.0", "level": "unit", "parameters": ["db"], "attributes": list}
        ],
        "devices": [{"name": "PLC1", "kind": "s7", "address": "192.0.2.1"}]
    })
}

fn tank(name: &str, db: &str, about: &str) -> Value {
    json!({"name": name, "version": "1.0.0", "template": "Tank", "parent": "Area1", "device": "PLC1",
           "description": about, "parameters": {"db": db}})
}

fn objects(tanks: &[Value]) -> Value {
    let mut all = vec![json!({"name": "Area1", "version": "1.0.0", "template": "Area"})];
    all.extend(tanks.iter().cloned());
    json!({ "instances": all })
}

fn documents(text: &str) -> Value {
    json!({"documents": [
        {"kind": "display", "name": "Tank 1", "doc": {"width": 800, "height": 1e2, "layers": [{"id": "l", "name": "L"}],
            "elements": [{"id": "t", "type": "text", "layer": "l", "text": text}, {"id": "s", "type": "symbol", "layer": "l", "symbol": "Vessel"}]}},
        {"kind": "symbol", "name": "Vessel", "doc": {"shapes": [{"id": "r", "type": "rect"}]}}
    ]})
}

async fn ask(st: &St, method: &str, path: &str, v: Value) -> Response {
    let mut r = Request::new(Body::from(v.to_string()));
    *r.method_mut() = method.parse().expect("method");
    *r.uri_mut() = path.parse().expect("path");
    *r.headers_mut() = headers("engineer");
    r.headers_mut()
        .insert("content-type", "application/json".parse().expect("header"));
    match crate::api::router(st.clone()).oneshot(r).await {
        Ok(r) => r,
        Err(e) => match e {},
    }
}

async fn finished(st: &St) -> Value {
    for _ in 0..600 {
        let v = body(ask(st, "GET", "/api/repository", json!(null)).await).await;
        if v["running"].is_null() {
            return v;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    panic!("not finished")
}

/// The state of every difference, by name.
async fn compared(st: &St) -> (Value, HashMap<String, String>) {
    assert_eq!(
        ask(st, "POST", "/api/repository/compare", json!(null))
            .await
            .status(),
        202
    );
    let v = finished(st).await;
    assert!(v["failure"].is_null(), "{v}");
    differing(st).await
}

async fn differing(st: &St) -> (Value, HashMap<String, String>) {
    let r = body(ask(st, "GET", "/api/repository/differences", json!(null)).await).await;
    let text = |i: &Value, k: &str| i[k].as_str().unwrap_or_default().to_string();
    let items = r["items"].as_array().expect("items").iter();
    let items = items.map(|i| (text(i, "name"), text(i, "state"))).collect();
    (r, items)
}

async fn pull_all(st: &St, r: &Value, names: &[(&str, &str)], deploy: bool) -> Value {
    let req = json!({"commit": r["commit"]["id"], "items": names, "deploy": deploy});
    let answer = ask(st, "POST", "/api/repository/pull", req).await;
    assert_eq!(answer.status(), 202);
    finished(st).await
}

fn wants(list: &[(&str, &str)]) -> HashMap<String, String> {
    let own = |(a, b): &(&str, &str)| ((*a).to_string(), (*b).to_string());
    list.iter().map(own).collect()
}

struct Place {
    root: PathBuf,
    conn: String,
}

/// `None` without SKIPPER_TEST_PG.
async fn place(name: &str) -> Option<Place> {
    let Ok(conn) = std::env::var("SKIPPER_TEST_PG") else {
        eprintln!("SKIPPER_TEST_PG not set, skipping");
        return None;
    };
    let c = skipper_historian::connect(&conn).await.expect("database");
    c.batch_execute(&format!(
        "DROP SCHEMA IF EXISTS {name} CASCADE; CREATE SCHEMA {name}"
    ))
    .await
    .expect("schema");
    let root = std::env::temp_dir().join(format!("skipper-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("work")).expect("folder");
    git(&root.join("work"), &["init", "-q", "-b", "main"]);
    let conn = format!("{conn} options='-c search_path={name}'");
    Some(Place { root, conn })
}

async fn environment(p: &Place, kind: &str) -> St {
    let mut st = Arc::into_inner(state("unused".into())).expect("shared");
    let cfg = format!("[historian]\nconn='x'\n[environment]\nid='e'\nkind='{kind}'");
    let cfg: Config = toml::from_str(&cfg).expect("config");
    st.environments = crate::environments::Environments::new(&cfg);
    st.repository = Repository::at(&p.root.join("fetched"));
    st.config = Some(Arc::new(
        ConfigStore::connect(&p.conn).await.expect("store"),
    ));
    st.config_conn = Some(p.conn.clone());
    let st = Arc::new(st);
    // The address itself is refused on the screen, so straight into the database.
    let c = database(&st).await.expect("database");
    c.execute(
        "INSERT INTO repository_link VALUES (true, $1, 'main', 'export', '', '', '', '', now(), 'test') ON CONFLICT DO NOTHING",
        &[&p.root.join("work").to_string_lossy().into_owned()],
    )
    .await
    .expect("link");
    st
}

#[tokio::test]
async fn from_a_repository_to_a_simulation() {
    let Some(p) = place("repository_pull").await else {
        return;
    };
    let (dir, st) = (p.root.join("work"), environment(&p, "simulation").await);
    commit(
        &dir,
        "First",
        &[
            ("export/templates.json", template(&[])),
            (
                "export/areas/a.json",
                objects(&[tank("TA100100", "1", ""), tank("TA100200", "2", "")]),
            ),
            ("export/displays/d.json", documents("one")),
            ("export/package.json", json!({"name": "x"})),
            ("elsewhere/c.json", objects(&[tank("TA999999", "9", "")])),
        ],
    );
    std::os::unix::fs::symlink("/etc/passwd", dir.join("export/link.json")).expect("link");
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "With a link"]);

    let (r, items) = compared(&st).await;
    assert_eq!(items.len(), 8, "{items:?}");
    assert!(items.values().all(|s| s == "new"));
    assert_eq!(r["commit"]["title"], "With a link");
    assert_eq!(r["other_files"], json!(["package.json"]));
    assert_eq!(r["problems"], json!([]));

    // One object brings its area, template and PLC; a display brings its symbol.
    let chosen = [("instance", "TA100100"), ("display", "Tank 1")];
    let v = pull_all(&st, &r, &chosen, true).await;
    assert!(v["failure"].is_null(), "{v}");
    assert_eq!(
        v["pulled"],
        json!({"saved": 5, "displays": 2, "texts": 0, "removed": 0, "deployed": true})
    );
    let (_, items) = differing(&st).await;
    assert_eq!(items, wants(&[("TA100200", "new")]));
    let store = st.config.clone().expect("store");
    assert_eq!(
        store
            .deployed("test")
            .await
            .expect("deployed")
            .instances
            .len(),
        2
    );
    assert_eq!(
        store
            .history(skipper_config::Kind::Instance, "TA100100")
            .await
            .expect("history")[0]
            .created_by,
        "engineer"
    );

    // Somebody works here, and the repository goes on.
    let v = pull_all(
        &st,
        &differing(&st).await.0,
        &[("instance", "TA100200")],
        false,
    )
    .await;
    assert_eq!(v["pulled"]["deployed"], json!(false), "{v}");
    let mut i = store.configured().await.expect("model").instances;
    i.retain(|i| i.name == "TA100200");
    i[0].parameters.insert("db".into(), "22".into());
    let mine = Changes {
        instances: i,
        ..Default::default()
    };
    store.save(&mine, "somebody", None).await.expect("save");
    commit(
        &dir,
        "Second",
        &[
            ("export/templates.json", template(&["Temperature"])),
            ("export/areas/a.json", objects(&[tank("TA100200", "2", "")])),
            ("export/displays/d.json", documents("two")),
        ],
    );
    let (r, items) = compared(&st).await;
    let want = [
        ("Tank", "changed_there"),
        ("Tank 1", "changed_there"),
        ("TA100100", "removed"),
        ("TA100200", "changed_here"),
    ];
    assert_eq!(items, wants(&want));
    let details = |n: &str| {
        r["items"]
            .as_array()
            .and_then(|l| l.iter().find(|i| i["name"] == n))
            .map(|i| i["details"].to_string())
    };
    assert!(details("Tank").is_some_and(|d| d.contains("Temperature")));

    // Changed after the comparison: not overwritten.
    let mut mine = mine;
    mine.instances[0]
        .parameters
        .insert("db".into(), "23".into());
    store.save(&mine, "somebody", None).await.expect("save");
    let v = pull_all(&st, &r, &[("instance", "TA100200")], false).await;
    assert_eq!(v["failure"]["code"], "moved", "{v}");
    assert_eq!(v["failure"]["errors"], json!(["TA100200"]));

    // Checked out by somebody else: refused, with the name.
    let o = skipper_config::checkout::ObjectRef {
        kind: skipper_config::Kind::Template,
        name: "Tank".into(),
    };
    store
        .check_out(std::slice::from_ref(&o), "somebody")
        .await
        .expect("check out");
    let (r, _) = compared(&st).await;
    let v = pull_all(&st, &r, &[("template", "Tank")], false).await;
    assert_eq!(v["failure"]["code"], "save", "{v}");
    assert!(v["failure"]["errors"][0]
        .as_str()
        .is_some_and(|e| e.contains("somebody")));
    store.check_in(&[o], "somebody").await.expect("check in");

    let all: Vec<(&str, &str)> = vec![
        ("template", "Tank"),
        ("display", "Tank 1"),
        ("instance", "TA100100"),
        ("instance", "TA100200"),
    ];
    let v = pull_all(&st, &r, &all, true).await;
    assert_eq!(
        v["pulled"],
        json!({"saved": 2, "displays": 1, "texts": 0, "removed": 1, "deployed": true}),
        "{v}"
    );
    assert_eq!(differing(&st).await.1, HashMap::new());

    // Only here, so never offered for removal.
    let own = Changes {
        instances: serde_json::from_value(json!([tank("TA100300", "3", "")])).expect("tank"),
        ..Default::default()
    };
    store.save(&own, "somebody", None).await.expect("save");
    let (r, items) = compared(&st).await;
    assert_eq!(items, wants(&[("TA100300", "only_here")]));
    let req = json!({"commit": r["commit"]["id"], "items": [["instance", "TA100300"]]});
    assert_eq!(
        ask(&st, "POST", "/api/repository/pull", req).await.status(),
        400
    );

    // A broken file does not look like removed objects.
    std::fs::write(dir.join("export/areas/a.json"), "{").expect("file");
    git(&dir, &["commit", "-q", "-am", "Broken"]);
    ask(&st, "POST", "/api/repository/compare", json!(null)).await;
    let v = finished(&st).await;
    assert_eq!(v["failure"]["code"], "content", "{v}");
    let _ = std::fs::remove_dir_all(&p.root);
}

/// The texts come along with the template that uses them, and are compared like the rest.
#[tokio::test]
async fn text_lists_are_pulled_too() {
    let Some(p) = place("repository_texts").await else {
        return;
    };
    let (dir, st) = (p.root.join("work"), environment(&p, "simulation").await);
    let mut plant = template(&[]);
    plant["templates"][1]["attributes"][0]["text_list"] = json!("Reasons");
    let lists = |text: &str| {
        json!({ "text_lists": [
            { "name": "Reasons", "texts": { "7": { "en": text, "nl": "Leeg" } } },
            { "name": "Tank", "texts": { "1": { "en": "Fill" } } },
            { "name": "Other", "texts": { "1": { "en": "x" } } }
        ] })
    };
    commit(
        &dir,
        "First",
        &[("export/t.json", plant), ("export/l.json", lists("Empty"))],
    );
    let (r, items) = compared(&st).await;
    assert_eq!(items["Reasons"], "new", "{items:?}");
    assert_eq!(r["other_files"], json!([]));
    let v = pull_all(&st, &r, &[("template", "Tank")], false).await;
    assert_eq!(
        v["pulled"],
        json!({"saved": 1, "displays": 0, "texts": 2, "removed": 0, "deployed": false}),
        "{v}"
    );
    let langs = ["nl".to_string(), "en".to_string()];
    let show = || {
        let got = st.live.texts.get().pick(&langs, true).into_iter();
        got.map(|t| format!("{} {}: {}", t.scope, t.step_no, t.text))
            .collect::<Vec<_>>()
    };
    assert_eq!(show(), ["Reasons 7: Leeg", "Tank 1: Fill"]);
    commit(
        &dir,
        "Second",
        &[(
            "export/l.json",
            json!({ "text_lists": [lists("Tank is empty")["text_lists"][0]] }),
        )],
    );
    let (r, items) = compared(&st).await;
    assert_eq!(items["Reasons"], "changed_there");
    // The other one is gone from git.
    assert_eq!(items["Tank"], "removed");
    let v = pull_all(
        &st,
        &r,
        &[("text_list", "Reasons"), ("text_list", "Tank")],
        false,
    )
    .await;
    assert!(v["failure"].is_null(), "{v}");
    assert_eq!(show(), ["Reasons 7: Leeg"]);
    let _ = std::fs::remove_dir_all(&p.root);
}

#[tokio::test]
async fn real_plcs_only_compare() {
    let Some(p) = place("repository_real").await else {
        return;
    };
    commit(
        &p.root.join("work"),
        "First",
        &[("export/t.json", template(&[]))],
    );
    for kind in ["production", "test"] {
        let st = environment(&p, kind).await;
        let (r, items) = compared(&st).await;
        assert_eq!(items.len(), 3);
        let req = json!({"commit": r["commit"]["id"], "items": [["template", "Tank"]]});
        let answer = ask(&st, "POST", "/api/repository/pull", req).await;
        assert_eq!(answer.status(), StatusCode::FORBIDDEN);
        assert_eq!(
            st.config
                .clone()
                .expect("store")
                .configured()
                .await
                .expect("model")
                .templates,
            []
        );
    }
    let _ = std::fs::remove_dir_all(&p.root);
}

#[tokio::test]
async fn the_link_keeps_its_secrets() {
    let Some(p) = place("repository_link").await else {
        return;
    };
    let mut st = Arc::into_inner(environment(&p, "test").await).expect("shared");
    st.secrets = crate::secrets::Secrets::from_text(&"k".repeat(40)).expect("key");
    let st = Arc::new(st);
    let put = |url: &str, password: Option<&str>| {
        let v = json!({"settings": {"url": url, "folder": "/export/"}, "password": password});
        let st = st.clone();
        async move { ask(&st, "PUT", "/api/repository", v).await }
    };
    let r = put("https://git.example.com/a/b.git", Some("geheim-1")).await;
    assert_eq!(r.status(), StatusCode::OK);
    let c = database(&st).await.expect("database");
    let stored = link(&c).await.expect("link").expect("link");
    assert!(crate::secrets::is_encrypted(&stored.password));
    assert_eq!(stored.settings.folder, "export");
    let v = body(ask(&st, "GET", "/api/repository", json!(null)).await).await;
    assert_eq!(v["link"]["has_password"], json!(true));
    assert!(
        !v.to_string().contains("geheim-1") && !v.to_string().contains("enc1:"),
        "{v}"
    );
    // Another path keeps the password, another server does not get it.
    assert_eq!(
        put("https://git.example.com/a/c.git", None).await.status(),
        200
    );
    assert_eq!(
        put("https://other.example.com/a/c.git", None)
            .await
            .status(),
        400
    );
    for wrong in ["file:///etc", "https://me:pw@git.example.com/a", "ext::sh"] {
        assert_eq!(put(wrong, None).await.status(), 400, "{wrong}");
    }
    let _ = std::fs::remove_dir_all(&p.root);
}

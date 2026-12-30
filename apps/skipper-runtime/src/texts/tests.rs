use super::*;
use crate::test_support::{body, headers, state};
use axum::extract::Request;
use tower::ServiceExt;

fn list(v: Value) -> Result<TextList, String> {
    serde_json::from_value::<TextList>(v)
        .map_err(|e| e.to_string())?
        .tidy()
}

fn text(scope: &str, no: i32, lang: &str, text: &str) -> StepText {
    StepText {
        scope: scope.into(),
        step_no: no,
        lang: lang.into(),
        text: text.into(),
        phase: None,
        phase_key: None,
    }
}

#[test]
fn a_list_is_checked_and_written_one_way() {
    let l = list(json!({
        "name": " Conditions ",
        "texts": { "12": { "EN": " Empty ", "nl": "" }, "13": { "en": " " } }
    }))
    .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(l.name, "Conditions");
    assert_eq!(l.rows(), [text("Conditions", 12, "en", "Empty")]);
    assert_eq!(TextList::from_rows("Conditions", &l.rows()), l);
    for wrong in [
        json!({ "name": "", "texts": {} }),
        json!({ "name": "a", "texts": { "1": { "not a language": "x" } } }),
        json!({ "name": "a", "texts": { "1": { "en": "x".repeat(MAX_TEXT + 1) } } }),
        json!({ "name": "a", "texts": { "1": { "en": "x" } }, "phases": { "1": { "nl": "y" } } }),
        json!({ "name": "a", "texts": {}, "other": 1 }),
    ] {
        assert!(list(wrong.clone()).is_err(), "{wrong}");
    }
}

#[test]
fn single_texts_get_the_base_language() {
    let mut second = text("Tank", 1, "EN", "Fill");
    second.phase = Some("Filling".into());
    let all = vec![
        text("Tank", 1, "", "Old"),
        second,
        text("Tank", 2, "nl", " "),
    ];
    let got = step_texts(all, "en").unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(got.len(), 1);
    assert_eq!((got[0].text.as_str(), got[0].lang.as_str()), ("Fill", "en"));
    assert_eq!(got[0].phase.as_deref(), Some("Filling"));
    assert!(step_texts(vec![text("", 1, "", "x")], "en").is_err());
}

async fn ask(st: &St, method: &str, path: &str, v: &Value, mark: Option<&str>) -> Response {
    let mut r = Request::builder().method(method).uri(path);
    for (k, v) in &headers("engineer") {
        r = r.header(k, v);
    }
    if let Some(m) = mark {
        r = r.header(header::IF_NONE_MATCH, m);
    }
    let r = r
        .header(header::CONTENT_TYPE, "application/json")
        .body(axum::body::Body::from(v.to_string()))
        .unwrap_or_else(|e| panic!("{e}"));
    routes()
        .with_state(st.clone())
        .oneshot(r)
        .await
        .unwrap_or_else(|e| match e {})
}

fn set(st: &St, number: i64, rows: Vec<StepText>) {
    let c = Catalogue {
        loaded: true,
        number,
        rows,
        ..Default::default()
    };
    *st.live
        .texts
        .0
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Arc::new(c);
}

/// A browser that has the texts gets no texts, until one changes.
#[tokio::test]
async fn a_browser_reads_the_lists_once() {
    let st = state(String::new());
    let rows = vec![
        text("Conditions", 12, "en", "Empty"),
        text("Conditions", 12, "nl", "Leeg"),
        text("Tank", 1, "en", "Fill"),
    ];
    set(&st, 1, rows.clone());
    let r = ask(&st, "GET", "/api/texts?lang=nl", &Value::Null, None).await;
    let mark = r.headers()[header::ETAG]
        .to_str()
        .unwrap_or_default()
        .to_string();
    assert_eq!(
        body(r).await["lists"],
        json!({ "Conditions": { "12": "Leeg" }, "Tank": { "1": "Fill" } })
    );
    let again = |lang: &'static str| {
        let (st, mark) = (st.clone(), mark.clone());
        async move {
            let path = format!("/api/texts?lang={lang}");
            let r = ask(&st, "GET", &path, &Value::Null, Some(&mark)).await;
            r.status()
        }
    };
    assert_eq!(again("nl").await, StatusCode::NOT_MODIFIED);
    assert_eq!(again("en").await, StatusCode::OK);
    // Another change that ends with the same texts is not a reason to send them again.
    set(&st, 2, rows.clone());
    assert_eq!(again("nl").await, StatusCode::NOT_MODIFIED);
    set(&st, 3, rows[..1].to_vec());
    assert_eq!(again("nl").await, StatusCode::OK);
}

/// Needs SKIPPER_TEST_PG; skipped otherwise.
#[tokio::test]
async fn saved_changed_and_removed() -> anyhow::Result<()> {
    let Ok(base) = std::env::var("SKIPPER_TEST_PG") else {
        return Ok(());
    };
    // A schema of its own, so that other tests can run at the same time.
    let schema = format!("texts_{}", std::process::id());
    let admin = skipper_historian::connect(&base).await?;
    admin
        .batch_execute(&format!("CREATE SCHEMA {schema}"))
        .await?;
    let conn = format!("{base} options='-c search_path={schema}'");
    let mut st = state(String::new());
    Arc::get_mut(&mut st)
        .ok_or_else(|| anyhow::anyhow!("shared"))?
        .config_conn = Some(conn.clone());
    let mut told = st.live.alarm_feed.tx.subscribe();

    let file = json!({
        "text_lists": [{ "name": "Conditions", "texts": { "1": { "en": "Empty", "nl": "Leeg" }, "2": { "en": "Full" } } }],
        "step_texts": [{ "scope": "Tank", "step_no": 10, "text": "Fill", "phase": "Filling" }]
    });
    let r = body(ask(&st, "POST", "/api/texts/import", &file, None).await).await;
    assert_eq!(r, json!({ "lists": 2, "texts": 3 }));
    // This server uses it at once, and tells its screens.
    assert!(told.try_recv()?.contains("texts"));
    let path = "/api/texts/list?name=Conditions";
    let open = body(ask(&st, "GET", path, &Value::Null, None).await).await;
    assert_eq!(open["list"], file["text_lists"][0]);

    let new = json!({ "name": "Conditions", "texts": { "2": { "en": "Tank is full" } } });
    let put = |mark: Value| json!({ "list": new, "mark": mark });
    let req = put(open["mark"].clone());
    let saved = ask(&st, "PUT", "/api/texts/list", &req, None).await;
    assert_eq!(saved.status(), StatusCode::OK);
    // Somebody who still has the old list on the screen does not undo that.
    let late = ask(&st, "PUT", "/api/texts/list", &req, None).await;
    assert_eq!(late.status(), StatusCode::CONFLICT);
    let r = body(ask(&st, "GET", "/api/texts", &Value::Null, None).await).await;
    assert_eq!(
        r["lists"],
        json!({ "Conditions": { "2": "Tank is full" }, "Tank": { "10": "Fill" } })
    );

    // Another server sees a change of the table, whoever makes it, and reads nothing without one.
    let other = Live::new(false);
    let c = connect(&conn).await?;
    update(&other, &c).await?;
    let before = other.texts.get();
    assert_eq!(before.rows.len(), 2);
    update(&other, &c).await?;
    assert!(Arc::ptr_eq(&before, &other.texts.get()));
    c.execute("DELETE FROM step_text WHERE scope = 'Tank'", &[])
        .await?;
    update(&other, &c).await?;
    assert_eq!(other.texts.get().rows.len(), 1);

    // An empty list is a list that is not there.
    let none = json!({ "list": { "name": "Conditions", "texts": {} } });
    ask(&st, "PUT", "/api/texts/list", &none, None).await;
    assert!(all(&c).await?.is_empty());
    admin
        .batch_execute(&format!("DROP SCHEMA {schema} CASCADE"))
        .await?;
    Ok(())
}

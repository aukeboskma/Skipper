//! Whole-batch reporting and late-data regressions against a real PostgreSQL server.
use chrono::{Duration, TimeZone, Utc};
use skipper_dwh::{LoadConfig, Loader};
use skipper_events::{BatchEvent, EventKind, Level};
use tokio_postgres::Client;

async fn db(base: &str, name: &str) -> String {
    let schema = format!("batch_{name}_{}", std::process::id());
    let c = skipper_historian::connect(base).await.expect("connect");
    c.batch_execute(&format!(
        "DROP SCHEMA IF EXISTS {schema} CASCADE; CREATE SCHEMA {schema}"
    ))
    .await
    .expect("schema");
    format!("{base} options='-csearch_path={schema}'")
}
async fn count(c: &Client, sql: &str) -> i64 {
    c.query_one(sql, &[]).await.expect(sql).get(0)
}

#[tokio::test]
async fn whole_batches_repeated_ids_missing_data_and_late_hold() {
    let Ok(base) = std::env::var("SKIPPER_TEST_PG") else {
        return;
    };
    let hist = db(&base, "hist").await;
    let warehouse = db(&base, "dwh").await;
    let mut h = skipper_historian::connect(&hist).await.expect("history");
    skipper_historian::schema::migrate(&mut h)
        .await
        .expect("history schema");
    skipper_events::schema::migrate(&mut h)
        .await
        .expect("event schema");
    let t0 = Utc
        .with_ymd_and_hms(2026, 11, 2, 0, 0, 0)
        .single()
        .expect("time");
    h.batch_execute(
        "INSERT INTO tag (name, data_type, unit) VALUES
        ('TA01.Flow', 'REAL', 'm3/h'), ('TA01.Pressure', 'REAL', 'bar'),
        ('TA01.Missing', 'REAL', 'bar')",
    )
    .await
    .expect("tags");
    for (tag, second, value) in [
        (1_i32, 0, 3600.0_f64),
        (2, 0, 999.0),
        (2, 300, 5.0),
        (2, 900, 7.0),
        (3, 7200, 12.0),
    ] {
        h.execute(
            "INSERT INTO sample (tag_id, ts, value_num, quality) VALUES ($1,$2,$3,0)",
            &[&tag, &(t0 + Duration::seconds(second)), &value],
        )
        .await
        .expect("sample");
    }
    let event = |batch: &str, second, level, element: &str, kind| BatchEvent {
        ts: t0 + Duration::seconds(second),
        unit: "TA01".into(),
        work_id: Some("W1".into()),
        batch_id: batch.into(),
        level,
        element: element.into(),
        step_no: None,
        event: kind,
        product: Some("P1".into()),
        recipe: None,
        recipe_version: None,
        source: "test".into(),
    };
    let mut events = Vec::new();
    for (name, start, end) in [
        ("B1", 300, 900),
        ("B1", 900, 1500),
        ("NO_STEPS", 1500, 2100),
        ("LATE", 3600, 4200),
    ] {
        events.push(event(name, start, Level::Batch, name, EventKind::Start));
        if start == 300 {
            // Phase spans both steps: adding all procedural totals doubles volume.
            events.push(event(name, 300, Level::Phase, "process", EventKind::Start));
            events.push(event(name, 300, Level::Step, "10", EventKind::Start));
            events.push(event(name, 600, Level::Step, "10", EventKind::End));
            events.push(event(name, 600, Level::Step, "20", EventKind::Start));
            events.push(event(name, 900, Level::Step, "20", EventKind::End));
            events.push(event(name, 900, Level::Phase, "process", EventKind::End));
        }
        if name == "LATE" {
            events.push(event(name, start, Level::Step, "10", EventKind::Start));
            events.push(event(name, end, Level::Step, "10", EventKind::End));
        }
        events.push(event(name, end, Level::Batch, name, EventKind::End));
    }
    events.push(event(
        "RUNNING",
        7200,
        Level::Batch,
        "RUNNING",
        EventKind::Start,
    ));
    let mut empty_start = event("EMPTY", 300, Level::Batch, "EMPTY", EventKind::Start);
    empty_start.unit = "TA02".into();
    let mut empty_end = empty_start.clone();
    empty_end.ts = t0 + Duration::seconds(900);
    empty_end.event = EventKind::Abort;
    events.extend([empty_start, empty_end]);
    skipper_events::store::insert(&h, &events)
        .await
        .expect("events");
    let d = skipper_historian::connect(&warehouse).await.expect("dwh");
    let mut loader = Loader::new(
        skipper_historian::connect(&hist).await.expect("hist"),
        d,
        LoadConfig::default(),
    )
    .await
    .expect("loader");
    loader.run_once(t0).await.expect("discover");
    skipper_dwh::set_kind(loader.dwh(), "TA01.Flow", "flow", None)
        .await
        .expect("kind");
    let now = t0 + Duration::hours(3) + Duration::minutes(10);
    let rep = loader.run_once(now).await.expect("load");
    assert_eq!(rep.batches_with_stats, 5);
    assert_eq!(rep.steps_with_stats, 4);
    let d = loader.dwh();
    assert_eq!(count(d, "SELECT count(*) FROM rpt.batch_summary WHERE batch_id='RUNNING' AND measurement_status='running'").await, 1);
    assert_eq!(count(d, "SELECT count(*) FROM rpt.batch_summary WHERE batch_id='EMPTY' AND status='aborted' AND measurement_status='no_tags'").await, 1);
    assert_eq!(count(d, "SELECT count(*) FROM rpt.batch_tag WHERE batch_id='LATE' AND tag_name='TA01.Flow' AND volume IS NULL AND good_pct=0").await, 1);
    let rows = d
        .query(
            "SELECT batch_key, volume FROM rpt.batch_tag
        WHERE batch_id = 'B1' AND tag_name = 'TA01.Flow' ORDER BY start_ts",
            &[],
        )
        .await
        .expect("batch measurements");
    assert_eq!(rows.len(), 2, "reused batch IDs remain distinct executions");
    assert_ne!(rows[0].get::<_, i64>(0), rows[1].get::<_, i64>(0));
    for row in rows {
        assert_eq!(row.get::<_, f64>(1), 600.0);
    }
    let old: f64 = d
        .query_one(
            "SELECT sum(f.tw_sum)/3600 FROM fact_step_tag f
        JOIN fact_step s USING(step_key) JOIN dim_tag t USING(tag_key)
        WHERE t.tag_name = 'TA01.Flow' AND s.start_ts < '2026-11-02 01:00+00'",
            &[],
        )
        .await
        .expect("old sum")
        .get(0);
    assert_eq!(
        old, 1200.0,
        "old step sum would double-count the first batch"
    );
    let volume: f64 = d
        .query_one(
            "SELECT volume FROM rpt.batch_tag WHERE batch_id='NO_STEPS'
        AND tag_name='TA01.Flow'",
            &[],
        )
        .await
        .expect("no steps")
        .get(0);
    assert_eq!(
        volume, 600.0,
        "gaps or absent steps do not omit batch measurements"
    );
    let peak: f64 = d
        .query_one(
            "SELECT max FROM rpt.batch_tag WHERE batch_id='B1'
        AND tag_name='TA01.Pressure' ORDER BY start_ts LIMIT 1",
            &[],
        )
        .await
        .expect("peak")
        .get(0);
    assert_eq!(peak, 5.0, "pre-batch pressure is not a peak in the batch");
    assert_eq!(
        count(
            d,
            "SELECT count(*) FROM rpt.batch_tag WHERE tag_name='TA01.Missing'
        AND avg IS NULL AND good_pct=0"
        )
        .await,
        4
    );
    assert_eq!(
        count(
            d,
            "SELECT count(*) FROM rpt.batch_summary WHERE measurement_status='incomplete'
        AND measured_tags=3"
        )
        .await,
        4
    );
    let comparison = d
        .query(
            "SELECT * FROM rpt.compare_batches(
        (SELECT min(batch_key) FROM dim_batch WHERE batch_id='B1'),
        (SELECT max(batch_key) FROM dim_batch WHERE batch_id='B1'))",
            &[],
        )
        .await
        .expect("compare");
    assert_eq!(comparison.len(), 3);
    let flow = comparison
        .iter()
        .find(|r| r.get::<_, String>(0) == "TA01.Flow")
        .expect("flow");
    assert_eq!(flow.get::<_, f64>(5), 0.0);
    assert_eq!(flow.get::<_, f64>(11), 0.0);
    assert_eq!(flow.get::<_, String>(13), "complete");
    let missing = comparison
        .iter()
        .find(|r| r.get::<_, String>(0) == "TA01.Missing")
        .expect("missing");
    assert_eq!(missing.get::<_, Option<f64>>(5), None);
    assert_eq!(missing.get::<_, String>(13), "incomplete");
    assert_eq!(
        count(d, "SELECT count(*) FROM rpt.compare_batches(-1,-2)").await,
        0
    );
    // Late sample in hour 0 changes the held value in hour 1 and a later batch.
    let late = t0 + Duration::seconds(3590);
    h.execute(
        "INSERT INTO sample (tag_id,ts,value_num,quality) VALUES (1,$1,7200,0)",
        &[&late],
    )
    .await
    .expect("late");
    h.execute(
        "INSERT INTO backfill_range (ts_from,ts_to,samples) VALUES ($1,$1,1)",
        &[&late],
    )
    .await
    .expect("range");
    let rep = loader.run_once(now).await.expect("reload");
    assert_eq!(rep.reloaded_hours, 2);
    assert_eq!(rep.steps_with_stats, 1, "later step also invalidated");
    assert_eq!(
        rep.batches_with_stats, 1,
        "later batch invalidated by the held late value"
    );
    let d = loader.dwh();
    let row = d
        .query_one(
            "SELECT volume, good_pct FROM rpt.batch_tag
        WHERE batch_id='LATE' AND tag_name='TA01.Flow'",
            &[],
        )
        .await
        .expect("late batch");
    assert_eq!(row.get::<_, f64>(0), 1200.0);
    assert_eq!(row.get::<_, f32>(1), 100.0);
    let hour1: f64 = d
        .query_one(
            "SELECT avg FROM rpt.tag_hour WHERE tag_name='TA01.Flow'
        AND hour=$1",
            &[&(t0 + Duration::hours(1))],
        )
        .await
        .expect("hour 1")
        .get(0);
    assert_eq!(hour1, 7200.0);
    let rep = loader.run_once(now).await.expect("idempotent");
    assert_eq!(
        (rep.batches_with_stats, rep.reloaded_hours, rep.hours),
        (0, 0, 0)
    );
    // Reapplying schema preserves dependent reports and measurements.
    let mut upgrade = skipper_historian::connect(&warehouse)
        .await
        .expect("upgrade");
    upgrade
        .batch_execute("CREATE VIEW saved_report AS SELECT * FROM rpt.batch_tag")
        .await
        .expect("dependent view");
    skipper_dwh::schema::migrate(&mut upgrade)
        .await
        .expect("repeat migration");
    assert_eq!(
        count(&upgrade, "SELECT count(*) FROM saved_report").await,
        12
    );
    skipper_dwh::set_kind(&upgrade, "TA01.Missing", "identity", None)
        .await
        .expect("dimension");
    assert_eq!(
        count(
            &upgrade,
            "SELECT count(*) FROM fact_batch_tag f JOIN dim_tag t USING(tag_key)
        WHERE t.role='dimension'"
        )
        .await,
        0
    );
    // Backlogs are bounded but drain completely over successive runs.
    upgrade.execute("INSERT INTO dim_batch(batch_id,unit,start_ts,end_ts,status)
        SELECT 'PAGE' || n, 'UNMAPPED', $1::timestamptz, $1::timestamptz + interval '1 minute', 'done'
          FROM generate_series(1,501) n", &[&t0]).await.expect("backlog");
    assert_eq!(
        loader
            .run_once(now)
            .await
            .expect("page 1")
            .batches_with_stats,
        500
    );
    assert_eq!(
        loader
            .run_once(now)
            .await
            .expect("page 2")
            .batches_with_stats,
        1
    );
    assert_eq!(
        loader
            .run_once(now)
            .await
            .expect("page 3")
            .batches_with_stats,
        0
    );
}

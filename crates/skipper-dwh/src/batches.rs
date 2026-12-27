//! Whole-batch measurements, independent of overlapping procedural elements.
//!
//! Read each finished batch directly from history. Adding step/phase totals would
//! double count overlaps and omit the time between steps. Missing tags get a row
//! with zero coverage, not a misleading zero measurement.

use crate::twa::{aggregate, Point};
use chrono::{DateTime, Duration, Utc};
use tokio_postgres::Client;

/// At most this many batches per run.
pub(crate) const PER_RUN: usize = 500;

pub(crate) const MIGRATION: &str = r#"
    ALTER TABLE dim_batch ADD COLUMN stats_at timestamptz;
    CREATE TABLE fact_batch_tag (
        batch_key bigint NOT NULL REFERENCES dim_batch ON DELETE CASCADE,
        tag_key integer NOT NULL REFERENCES dim_tag,
        avg double precision, min double precision, max double precision,
        first double precision, last double precision,
        samples integer NOT NULL, good_pct real NOT NULL,
        tw_sum double precision NOT NULL, good_secs real NOT NULL,
        increase double precision NOT NULL, transitions integer NOT NULL,
        PRIMARY KEY (batch_key, tag_key)
    );
    CREATE INDEX dim_batch_stats_pending ON dim_batch (end_ts) WHERE stats_at IS NULL;
    CREATE INDEX fact_alarm_batch ON fact_alarm (batch_key) WHERE batch_key IS NOT NULL;
    COMMENT ON TABLE fact_batch_tag IS
        'Direct aggregation over [batch start, batch end), never the sum of overlapping steps';
"#;

pub(crate) const VIEWS: &str = r#"
    CREATE OR REPLACE VIEW rpt.batch_summary AS
    SELECT b.batch_key, b.batch_id, b.work_id, b.unit, b.product, b.recipe, b.recipe_version,
           b.start_ts, b.end_ts, b.status, b.holds,
           extract(epoch FROM b.end_ts - b.start_ts)::double precision AS duration_s,
           b.stats_at,
           CASE WHEN b.end_ts IS NULL THEN 'running'
                WHEN b.stats_at IS NULL THEN 'pending'
                WHEN coalesce(m.tags, 0) = 0 THEN 'no_tags'
                WHEN m.min_good_pct < 100 THEN 'incomplete'
                ELSE 'complete' END AS measurement_status,
           coalesce(m.tags, 0) AS measured_tags, m.min_good_pct,
           (SELECT count(*) FROM fact_step s WHERE s.batch_key = b.batch_key) AS procedural_elements,
           (SELECT count(*) FROM fact_alarm a WHERE a.batch_key = b.batch_key) AS alarms,
           (SELECT count(*) FROM fact_alarm a WHERE a.batch_key = b.batch_key
               AND a.ended_at IS NULL) AS open_alarms
      FROM dim_batch b
      LEFT JOIN LATERAL (
          SELECT count(*) AS tags, min(good_pct) AS min_good_pct
            FROM fact_batch_tag f WHERE f.batch_key = b.batch_key
      ) m ON true;

    -- Same-unit comparisons use exact tag names, never a guessed mapping.
    CREATE OR REPLACE FUNCTION rpt.compare_batches(reference_key bigint, candidate_key bigint)
    RETURNS TABLE (
        tag_name text, eng_unit text, kind text,
        reference_avg double precision, candidate_avg double precision, avg_delta double precision,
        reference_max double precision, candidate_max double precision, max_delta double precision,
        reference_good_pct real, candidate_good_pct real,
        volume_delta double precision, increase_delta double precision, comparison_status text
    ) LANGUAGE sql STABLE AS $compare$
        WITH r AS (SELECT * FROM rpt.batch_tag WHERE batch_key = reference_key),
             c AS (SELECT * FROM rpt.batch_tag WHERE batch_key = candidate_key)
        SELECT coalesce(r.tag_name, c.tag_name), coalesce(r.eng_unit, c.eng_unit),
               coalesce(r.kind, c.kind), r.avg, c.avg, c.avg - r.avg,
               r.max, c.max, c.max - r.max, r.good_pct, c.good_pct,
               c.volume - r.volume, c.increase - r.increase,
               CASE WHEN rb.stats_at IS NULL OR cb.stats_at IS NULL THEN 'pending'
                    WHEN r.tag_name IS NULL OR c.tag_name IS NULL THEN 'missing_tag'
                    WHEN r.good_pct < 100 OR c.good_pct < 100 THEN 'incomplete'
                    ELSE 'complete' END
          FROM r FULL JOIN c USING (tag_name)
          CROSS JOIN rpt.batch_summary rb CROSS JOIN rpt.batch_summary cb
         WHERE rb.batch_key = reference_key AND cb.batch_key = candidate_key
           AND rb.unit = cb.unit
         ORDER BY coalesce(r.tag_name, c.tag_name)
    $compare$;
"#;

/// Returns the number of batches processed. Bounded so a backlog does not block
/// alarms/events forever; callers continue on the next run.
pub(crate) async fn load(
    hist: &Client,
    dwh: &mut Client,
    max_hold: Duration,
) -> Result<usize, tokio_postgres::Error> {
    let rows = dwh
        .query(
            "SELECT batch_key, unit, start_ts, end_ts FROM dim_batch
          WHERE stats_at IS NULL AND end_ts > start_ts
            AND end_ts <= (SELECT watermark FROM load_state WHERE source = 'tag_hours')
          ORDER BY end_ts, batch_key LIMIT $1",
            &[&(PER_RUN as i64)],
        )
        .await?;
    for batch in &rows {
        let key: i64 = batch.get(0);
        let unit: String = batch.get(1);
        let start: DateTime<Utc> = batch.get(2);
        let end: DateTime<Utc> = batch.get(3);
        let tags = dwh
            .query(
                "SELECT hist_tag_id, tag_key FROM dim_tag
              WHERE role = 'fact' AND coalesce(unit_name, object_name) = $1
              ORDER BY tag_key",
                &[&unit],
            )
            .await?;
        let seconds = (end - start).num_milliseconds() as f64 / 1000.0;
        let tx = dwh.transaction().await?;
        tx.execute("DELETE FROM fact_batch_tag WHERE batch_key = $1", &[&key])
            .await?;
        for tag in tags {
            let id: i32 = tag.get(0);
            let tag_key: i32 = tag.get(1);
            // One statement gives the predecessor and the batch samples the same
            // source snapshot. Memory is bounded to one tag over one batch.
            let points = hist
                .query(
                    "(SELECT ts, value_num, quality FROM sample
                   WHERE tag_id = $1 AND ts < $2 AND ts >= $4
                   ORDER BY ts DESC LIMIT 1)
                 UNION ALL
                 (SELECT ts, value_num, quality FROM sample
                   WHERE tag_id = $1 AND ts >= $2 AND ts < $3)
                 ORDER BY ts",
                    &[&id, &start, &end, &(start - max_hold)],
                )
                .await?;
            let points: Vec<Point> = points
                .iter()
                .map(|r| Point {
                    ts: r.get(0),
                    value: r.get(1),
                    good: r.get::<_, i16>(2) == 0,
                })
                .collect();
            let previous = points.first().copied().filter(|p| p.ts < start);
            let samples = if previous.is_some() {
                &points[1..]
            } else {
                &points[..]
            };
            let (parts, _) = aggregate(previous, samples, &[start, end], Some(max_hold));
            let p = parts[0];
            tx.execute(
                "INSERT INTO fact_batch_tag
                 (batch_key, tag_key, avg, min, max, first, last, samples, good_pct,
                  tw_sum, good_secs, increase, transitions)
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13)",
                &[
                    &key,
                    &tag_key,
                    &p.avg(),
                    &p.min,
                    &p.max,
                    &p.first,
                    &p.last,
                    &(p.samples as i32),
                    &(p.good_pct(seconds) as f32),
                    &p.tw_sum,
                    &(p.good_secs as f32),
                    &p.increase,
                    &(p.transitions as i32),
                ],
            )
            .await?;
        }
        tx.execute(
            "UPDATE dim_batch SET stats_at = now() WHERE batch_key = $1",
            &[&key],
        )
        .await?;
        tx.commit().await?;
    }
    Ok(rows.len())
}

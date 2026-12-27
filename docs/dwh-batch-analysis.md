# Batch analysis in the data warehouse

Report contract **1.3.0** adds whole-batch measurements, a quality-aware overview and
comparison with a reference batch. These are PostgreSQL report interfaces; this change
adds no browser screen or automatic process diagnosis.

## Why whole-batch measurements

An ISA-88 phase can contain operations or PLC steps. Summing their measurements counts
some time more than once. Periods without a step would be omitted. `fact_batch_tag`
therefore reads the historian directly over **[start_ts, end_ts)**, once per batch/tag.
A 600-second batch at 3600 m3/h has a volume of 600 m3, even if a phase and its two
300-second steps all describe it. `fact_step_tag` remains available for step analysis.

The unique execution identifier is **batch_key**. A reused batch number on the same
machine remains a separate execution. Join or compare executions by that key, never by
batch number alone.

Only finished batches with a positive duration and an end at or before the hourly
loader watermark are calculated. Both done and aborted batches are included; filter
status explicitly when selecting a reference. Running batches have no provisional
whole-batch total. Each run processes at most 500 batches; `run` and `once` continue
while a full page was processed. Each batch's replacement and `stats_at` update commit
together, so a failed load can be retried.

## Overview

```sql
SELECT batch_key, batch_id, unit, product, start_ts, end_ts,
       duration_s, status, measurement_status, measured_tags,
       min_good_pct, holds, alarms, open_alarms
  FROM rpt.batch_summary
 ORDER BY start_ts DESC;
```

| measurement_status | Meaning |
|---|---|
| running | No end has been received |
| pending | Closed but not calculated, or awaiting recalculation |
| no_tags | Calculated, but no numeric fact tags mapped to this unit |
| incomplete | At least one mapped tag has less than 100% good coverage |
| complete | All mapped fact tags have 100% good coverage |

`complete` describes **measurement coverage**, not product quality, absence of alarms,
MES order completion or process approval. A deliberately unused sensor can make the
batch incomplete. `procedural_elements` counts all recorded non-batch levels; nested
phases and steps are not mutually exclusive and their durations must not be added.
Alarm counts use the existing unit/batch attribution at alarm raise time.

## Measurements and pressure peaks

```sql
SELECT batch_key, batch_id, tag_name, eng_unit, avg, min, max,
       first, last, good_pct, samples, volume, increase, on_seconds
  FROM rpt.batch_tag
 WHERE batch_key = 123 AND stats_at IS NOT NULL
 ORDER BY tag_name;
```

- Averages are weighted by **good time**, not sample count. Missing/bad-quality time
  is excluded from the average and lowers `good_pct`.
- A mapped numeric tag without usable data still gets a row: `avg`, `min`, `max` are
  NULL and coverage is zero. Derived volume/increase/on-time/switchings are also
  NULL at zero coverage, so missing consumption cannot be mistaken for zero.
- `max` retains recorded pressure peaks. The DWH does not retain their exact
  timestamps, duration or surrounding raw samples: use the historian for that.
  Peaks never logged by the PLC/historian cannot be reconstructed here.
- `volume = tw_sum / 3600` assumes a flow in units **per hour**, as in the existing
  report contract. There is no automatic conversion from l/min or kg/s.
- `increase` uses the existing counter policy: a decrease is treated as a reset,
  not as a known-width rollover. Bad quality or an expired hold breaks continuity.
- `on_seconds` and `switchings` apply to digital tags.

## Compare with a reference execution

```sql
-- First argument: reference batch_key. Second: candidate batch_key.
SELECT * FROM rpt.compare_batches(123, 124);
```

This returns exact tag-name matches (including tags present on only one side),
averages, maxima, coverage and candidate-minus-reference differences. The status is
`pending`, `missing_tag`, `incomplete` or `complete`. Differences are still shown for
incomplete data, but do not establish a process deviation. Missing measurements stay
NULL. No percentages with a zero reference or guessed tag mappings are used.

Both executions must exist and belong to the same unit; otherwise no rows are returned.
Choose the same product and recipe/version when appropriate. The function does not
assert recipe equivalence, normalise by batch size or certify a reference as good.

## Late data and interval boundaries

A delayed sample can remain in effect beyond its own timestamp, up to `max_hold`.
The loader now reloads hours and invalidates step and batch statistics through
`ts_to + max_hold`, including the following hour. This conservative horizon can
recalculate more data than strictly necessary. It is safe to repeat a completed run.
A value replaced at the interval's start, or already expired there, no longer becomes
that interval's minimum/maximum/first value.

## Upgrade and operational limits

1. Back up the warehouse and test the upgrade on a copy. Apply with the updated
   `skipper-dwh` loader; migration 4 is automatic and report version becomes 1.3.0.
2. Existing `rpt.batch_tag` column names, order and types are preserved; new columns
   are appended. **Semantics change:** results are per execution over the whole batch,
   not a sum of steps. Running batches no longer produce partial totals in this view.
3. The new fact table starts empty. Existing finished batches are recomputed from
   retained raw historian data in pages. During catch-up the summary says `pending`
   and the measurement view can temporarily contain fewer rows. Schedule this work.
4. If raw history has expired, historical totals cannot be recovered from nested
   step sums without assumptions. Coverage will expose that missing data.
5. The loader uses the current tag-to-unit mapping, as the existing step loader does.
   Historical tag membership is not versioned. After deliberately changing mappings
   or re-enabling a numeric tag, stop the loader, mark the intended closed batches
   `stats_at = NULL`, then run `skipper-dwh once`. Review historical attribution first.
6. After the migration an older `skipper-dwh` no longer starts on this warehouse
   (`cannot drop columns from view`). When reverting, restore the pre-upgrade warehouse
   backup too.
7. Existing hourly and step rows affected by the boundary fix are not all rebuilt
   automatically. To rebuild a period, with its steps and batches, register it in the
   history database as if it had arrived late; the loader does it in its next run:

   ```sql
   INSERT INTO backfill_range (ts_from, ts_to, samples)
   VALUES ('2026-12-01 00:00+01', '2026-12-08 00:00+01', 0);
   ```
8. Loading is one source query per tag per batch. Memory is bounded to that tag's
   batch history, not to a fixed number of samples. Benchmark long/high-frequency
   batches before a large historical rebuild. No production-scale benchmark is claimed.
9. Zero/negative-duration batches remain pending; investigate their source events.
   Fully out-of-order batch event repair is outside this change.

## Verification

```bash
export SKIPPER_TEST_PG='host=127.0.0.1 user=skipper dbname=skipper_test'
cargo test -p skipper-dwh -p skipper-dwh-cli -- --test-threads=1
```

The batch integration test covers nested phase/step totals, reused batch IDs,
no-step batches, missing measurements, reference comparison, late data crossing an
hour/batch boundary, idempotency, repeat migration and removal of dimension-tag facts.
The aggregation tests include replaced and expired values on interval boundaries.

//! Step texts, phases and phase views in the configuration database.
//!
//! A PLC step number means nothing to an operator; the catalogue gives it a text
//! per language and, optionally, the phase it belongs to (heating, cooling,
//! circulating, emptying, ...). A text that is missing in the user's language falls
//! back to the base language, then to any language. Consecutive steps of the same phase form one phase on
//! the trend's phase timeline.
//!
//! `scope` is a unit (`FT01`), a template (`Fermenter`) or `*`; a lookup tries them
//! in that order, so a text for the template serves every unit of that kind and a
//! unit can still deviate.
//!
//! A *phase view* names the attributes of a unit worth seeing for one phase. When
//! the user clicks a phase the trend tool opens with these pens; without a view it
//! takes the unit's facts from the model.
//!
//! Nothing reads the tables while a screen is being used: [`crate::texts`] keeps them in memory
//! and serves them as text lists. A `scope` that is neither a unit nor a template is such a list.
//!
//! The tables have their own entry (`steptext`) in `skipper_schema`, independent of
//! the configuration store's migrations.

use serde::{Deserialize, Serialize};
use tokio_postgres::{Client, GenericClient};
use tracing::info;

const MIGRATIONS: &[(i32, &str)] = &[
    (
        1,
        r#"
        CREATE TABLE step_text (
            scope      text NOT NULL,
            step_no    integer NOT NULL,
            lang       text NOT NULL DEFAULT 'nl',
            text       text NOT NULL,
            phase      text,
            changed_by text,
            changed_at timestamptz NOT NULL DEFAULT now(),
            PRIMARY KEY (scope, step_no, lang)
        );
        COMMENT ON TABLE step_text IS 'Text and phase per PLC step number; scope = unit, template or *';
        CREATE TABLE phase_view (
            scope      text NOT NULL,
            phase      text NOT NULL,
            attributes text[] NOT NULL,
            changed_by text,
            changed_at timestamptz NOT NULL DEFAULT now(),
            PRIMARY KEY (scope, phase)
        );
        COMMENT ON TABLE phase_view IS 'Attributes (relative to the unit) the trend tool shows for a phase';
        "#,
    ),
    (
        2,
        r#"
        CREATE TABLE step_text_change (
            only_row boolean PRIMARY KEY DEFAULT true CHECK (only_row),
            number   bigint NOT NULL
        );
        COMMENT ON TABLE step_text_change IS 'Goes up with every change of the texts, so that a server knows when to read them again';
        INSERT INTO step_text_change (number) VALUES (1);
        CREATE FUNCTION step_text_changed() RETURNS trigger LANGUAGE plpgsql AS $$
        BEGIN
            UPDATE step_text_change SET number = number + 1;
            RETURN NULL;
        END $$;
        CREATE TRIGGER changed AFTER INSERT OR UPDATE OR DELETE OR TRUNCATE ON step_text
            FOR EACH STATEMENT EXECUTE FUNCTION step_text_changed();
        CREATE TRIGGER changed AFTER INSERT OR UPDATE OR DELETE OR TRUNCATE ON phase_view
            FOR EACH STATEMENT EXECUTE FUNCTION step_text_changed();
        "#,
    ),
];

pub async fn migrate(client: &mut Client) -> Result<(), tokio_postgres::Error> {
    let tx = client.transaction().await?;
    tx.execute("SELECT pg_advisory_xact_lock(7_202_613)", &[])
        .await?;
    tx.batch_execute(
        "CREATE TABLE IF NOT EXISTS skipper_schema (
            component  text NOT NULL,
            version    integer NOT NULL,
            applied_at timestamptz NOT NULL DEFAULT now(),
            PRIMARY KEY (component, version)
        )",
    )
    .await?;
    let current: i32 = tx
        .query_one(
            "SELECT coalesce(max(version), 0) FROM skipper_schema WHERE component = 'steptext'",
            &[],
        )
        .await?
        .get(0);
    for (version, sql) in MIGRATIONS.iter().filter(|(v, _)| *v > current) {
        info!(version, "applying steptext migration");
        tx.batch_execute(sql).await?;
        tx.execute(
            "INSERT INTO skipper_schema (component, version) VALUES ('steptext', $1)",
            &[version],
        )
        .await?;
    }
    tx.commit().await
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct StepText {
    pub scope: String,
    pub step_no: i32,
    /// Language of `text` and `phase`. A request without it stores the text in the
    /// runtime's base language.
    #[serde(default)]
    pub lang: String,
    pub text: String,
    #[serde(default)]
    pub phase: Option<String>,
    /// Language-independent name of the phase: the phase in the base language (or,
    /// without a base-language text, in the first language that has one). Steps are
    /// grouped into phases, and phase views are looked up, by this key, so they
    /// work the same in every language.
    #[serde(default, skip_deserializing, skip_serializing_if = "Option::is_none")]
    pub phase_key: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PhaseView {
    pub scope: String,
    /// Phase key (see [`StepText::phase_key`]).
    pub phase: String,
    pub attributes: Vec<String>,
}

/// One text per scope and step: in the first language of `langs` that has one
/// (`langs` = the user's language, its parent language, the base language). With
/// `any_language`, a step that has a text only in other languages still gets one,
/// so an untranslated catalogue shows something rather than nothing. The last entry
/// of `langs` is the base language, which fixes `phase_key`. `all` has the texts of one
/// step next to each other, as [`read`] gives them.
pub fn pick(all: &[StepText], langs: &[String], any_language: bool) -> Vec<StepText> {
    let base = langs.last().map_or("en", String::as_str);
    let place = |t: &StepText| langs.iter().position(|l| *l == t.lang);
    all.chunk_by(|a, b| a.step_no == b.step_no && a.scope == b.scope)
        .filter_map(|step| {
            let best = step
                .iter()
                .filter(|t| any_language || place(t).is_some())
                .min_by_key(|t| (place(t).unwrap_or(usize::MAX), &t.lang))?;
            let of_base = step
                .iter()
                .find(|t| t.lang == base && t.phase.is_some())
                .or_else(|| step.iter().find(|t| t.phase.is_some()));
            Some(StepText {
                phase_key: of_base.and_then(|t| t.phase.clone()),
                ..best.clone()
            })
        })
        .collect()
}

/// The number that goes up with every change.
pub async fn change(client: &impl GenericClient) -> Result<i64, tokio_postgres::Error> {
    let row = client.query_one("SELECT number FROM step_text_change", &[]);
    Ok(row.await?.get(0))
}

/// All texts, by scope, step and language; of one scope with `scope`.
pub async fn read(
    client: &impl GenericClient,
    scope: Option<&str>,
) -> Result<Vec<StepText>, tokio_postgres::Error> {
    let rows = client
        .query(
            r#"SELECT scope, step_no, lang, text, phase FROM step_text
                WHERE $1::text IS NULL OR scope = $1
                ORDER BY scope COLLATE "C", step_no, lang COLLATE "C""#,
            &[&scope],
        )
        .await?;
    Ok(rows
        .iter()
        .map(|r| StepText {
            scope: r.get(0),
            step_no: r.get(1),
            lang: r.get(2),
            text: r.get(3),
            phase: r.get(4),
            phase_key: None,
        })
        .collect())
}

/// What to do with a text that exists already.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Existing {
    Keep,
    Overwrite,
}

/// Insert many texts at once. Returns how many were added or changed.
pub async fn put_all(
    client: &impl GenericClient,
    texts: &[StepText],
    existing: Existing,
    user: &str,
) -> Result<u64, tokio_postgres::Error> {
    let column = |f: fn(&StepText) -> &str| texts.iter().map(f).collect::<Vec<&str>>();
    let numbers: Vec<i32> = texts.iter().map(|t| t.step_no).collect();
    let phases: Vec<Option<&str>> = texts.iter().map(|t| t.phase.as_deref()).collect();
    let conflict = match existing {
        Existing::Keep => "DO NOTHING",
        Existing::Overwrite => {
            "DO UPDATE SET text = EXCLUDED.text, phase = EXCLUDED.phase,
                           changed_by = EXCLUDED.changed_by, changed_at = now()
              WHERE (s.text, s.phase) IS DISTINCT FROM (EXCLUDED.text, EXCLUDED.phase)"
        }
    };
    let sql = format!(
        "INSERT INTO step_text AS s (scope, step_no, lang, text, phase, changed_by)
         SELECT scope, step_no, lang, text, phase, $6
           FROM unnest($1::text[], $2::int[], $3::text[], $4::text[], $5::text[])
             AS t(scope, step_no, lang, text, phase)
         ON CONFLICT (scope, step_no, lang) {conflict}"
    );
    client
        .execute(
            &sql,
            &[
                &column(|t| &t.scope),
                &numbers,
                &column(|t| &t.lang),
                &column(|t| &t.text),
                &phases,
                &user,
            ],
        )
        .await
}

/// Make the texts of `scope` exactly `texts`; none removes the list. Texts that stay the
/// same keep who wrote them.
pub async fn replace(
    client: &impl GenericClient,
    scope: &str,
    texts: &[StepText],
    user: &str,
) -> Result<(), tokio_postgres::Error> {
    let numbers: Vec<i32> = texts.iter().map(|t| t.step_no).collect();
    let langs: Vec<&str> = texts.iter().map(|t| t.lang.as_str()).collect();
    client
        .execute(
            "DELETE FROM step_text s WHERE scope = $1 AND NOT EXISTS (
                 SELECT 1 FROM unnest($2::int[], $3::text[]) AS k(step_no, lang)
                  WHERE k.step_no = s.step_no AND k.lang = s.lang)",
            &[&scope, &numbers, &langs],
        )
        .await?;
    put_all(client, texts, Existing::Overwrite, user).await?;
    Ok(())
}

/// Insert or replace one text; an empty text deletes it. Returns the previous one.
pub async fn put(
    client: &Client,
    t: &StepText,
    user: &str,
) -> Result<Option<StepText>, tokio_postgres::Error> {
    let old = client
        .query_opt(
            "SELECT scope, step_no, lang, text, phase FROM step_text WHERE scope = $1 AND step_no = $2 AND lang = $3",
            &[&t.scope, &t.step_no, &t.lang],
        )
        .await?
        .map(|r| StepText {
            scope: r.get(0),
            step_no: r.get(1),
            lang: r.get(2),
            text: r.get(3),
            phase: r.get(4),
            phase_key: None,
        });
    let phase = t.phase.as_deref().map(str::trim).filter(|p| !p.is_empty());
    if t.text.trim().is_empty() {
        client
            .execute(
                "DELETE FROM step_text WHERE scope = $1 AND step_no = $2 AND lang = $3",
                &[&t.scope, &t.step_no, &t.lang],
            )
            .await?;
    } else {
        client
            .execute(
                "INSERT INTO step_text (scope, step_no, lang, text, phase, changed_by)
                 VALUES ($1, $2, $3, $4, $5, $6)
                 ON CONFLICT (scope, step_no, lang)
                 DO UPDATE SET text = EXCLUDED.text, phase = EXCLUDED.phase,
                               changed_by = EXCLUDED.changed_by, changed_at = now()",
                &[&t.scope, &t.step_no, &t.lang, &t.text.trim(), &phase, &user],
            )
            .await?;
    }
    Ok(old)
}

pub async fn views(client: &impl GenericClient) -> Result<Vec<PhaseView>, tokio_postgres::Error> {
    let rows = client
        .query(
            "SELECT scope, phase, attributes FROM phase_view ORDER BY scope, phase",
            &[],
        )
        .await?;
    Ok(rows
        .iter()
        .map(|r| PhaseView {
            scope: r.get(0),
            phase: r.get(1),
            attributes: r.get(2),
        })
        .collect())
}

/// Insert or replace a phase view; no attributes deletes it.
pub async fn put_view(
    client: &Client,
    v: &PhaseView,
    user: &str,
) -> Result<(), tokio_postgres::Error> {
    if v.attributes.is_empty() {
        client
            .execute(
                "DELETE FROM phase_view WHERE scope = $1 AND phase = $2",
                &[&v.scope, &v.phase],
            )
            .await?;
    } else {
        client
            .execute(
                "INSERT INTO phase_view (scope, phase, attributes, changed_by) VALUES ($1, $2, $3, $4)
                 ON CONFLICT (scope, phase)
                 DO UPDATE SET attributes = EXCLUDED.attributes, changed_by = EXCLUDED.changed_by, changed_at = now()",
                &[&v.scope, &v.phase, &v.attributes, &user],
            )
            .await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(no: i32, lang: &str, text: &str, phase: Option<&str>) -> StepText {
        StepText {
            scope: "Fermenter".into(),
            step_no: no,
            lang: lang.into(),
            text: text.into(),
            phase: phase.map(String::from),
            phase_key: None,
        }
    }

    #[test]
    fn the_nearest_language() {
        let all = [
            t(1, "de", "Heizen", Some("Heizung")),
            t(1, "en", "Heat", Some("Heating")),
            t(1, "nl", "Opwarmen", Some("Verwarmen")),
            t(2, "de", "Leeren", Some("Leerung")),
        ];
        let show = |langs: &[&str], any: bool| -> Vec<(i32, String, String)> {
            let langs: Vec<String> = langs.iter().map(ToString::to_string).collect();
            pick(&all, &langs, any)
                .into_iter()
                .map(|t| (t.step_no, t.text, t.phase_key.unwrap_or_default()))
                .collect()
        };
        let row = |n: i32, a: &str, b: &str| (n, a.to_string(), b.to_string());
        assert_eq!(
            show(&["nl-BE", "nl", "en"], true),
            [row(1, "Opwarmen", "Heating"), row(2, "Leeren", "Leerung")]
        );
        assert_eq!(show(&["fr", "en"], false), [row(1, "Heat", "Heating")]);
    }
}

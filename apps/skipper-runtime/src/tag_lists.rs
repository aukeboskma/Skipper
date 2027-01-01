//! Parts of the lists of tags and objects. A plant has more than a hundred thousand tags; a screen that opens
//! asks for the ones it shows and not for all of them (`docs/performance.md`).
//!
//! | Query of `GET /api/tags` | Gives                                                       |
//! |--------------------------|-------------------------------------------------------------|
//! | (none)                   | Every tag                                                   |
//! | `object=TA100100`        | The tags of this object, also of the parts in its name      |
//! | `entry=1`                | The values for manual entry                                 |
//! | `q=level&limit=200`      | With this text in the name or description; without a text   |
//! |                          | all but the parameters                                      |
//! | `after=TA100100.Level`   | The next ones, for a list that grows while scrolling        |
//!
//! | Query of `GET /api/objects` | Gives                                                    |
//! |-----------------------------|----------------------------------------------------------|
//! | (none)                      | Every object                                             |
//! | `places=1`                  | The areas, for a tree of the plant; `with=TA100100` also |
//! |                             | gives that object and what is above it                   |
//! | `prefix=TA100100_`          | The objects whose name starts like this                  |
//!
//! Tags are always sorted by name, and always only what the role of the user may see.

use crate::api::{ObjectInfo, TagInfo};
use crate::roles::{Scope, Shown};
use serde::Deserialize;
use std::collections::HashMap;

#[derive(Debug, Default, Deserialize)]
pub struct TagQuery {
    object: Option<String>,
    entry: Option<u8>,
    q: Option<String>,
    after: Option<String>,
    limit: Option<usize>,
}

impl TagQuery {
    /// `text`: `q` in lower case.
    fn wants(&self, t: &TagInfo, text: Option<&str>) -> bool {
        if let Some(o) = &self.object {
            let part = t.name.strip_prefix(o.as_str());
            if !part.is_some_and(|rest| rest.starts_with('.')) {
                return false;
            }
        }
        if self.entry == Some(1) && !t.operate.as_ref().is_some_and(|o| o.entry.is_some()) {
            return false;
        }
        if self.after.as_ref().is_some_and(|a| t.name <= *a) {
            return false;
        }
        match text {
            None => true,
            Some("") => !t.parameter,
            Some(q) => {
                t.name.to_lowercase().contains(q)
                    || t.description.to_lowercase().contains(q)
                    || t.description_i18n
                        .values()
                        .any(|d| d.to_lowercase().contains(q))
            }
        }
    }
}

pub fn select(all: &HashMap<String, TagInfo>, q: &TagQuery, scope: &Scope) -> Vec<Shown<TagInfo>> {
    let text = q.q.as_ref().map(|t| t.trim().to_lowercase());
    let mut list: Vec<&TagInfo> = all
        .values()
        .filter(|t| q.wants(t, text.as_deref()) && scope.sees_tag(&t.name))
        .collect();
    // Only what is sent has to be in order.
    if let Some(limit) = q.limit.filter(|l| *l < list.len()) {
        list.select_nth_unstable_by(limit, |a, b| a.name.cmp(&b.name));
        list.truncate(limit);
    }
    list.sort_unstable_by(|a, b| a.name.cmp(&b.name));
    list.into_iter()
        .map(|t| Shown {
            view_only: !scope.operates_tag(&t.name),
            row: t.clone(),
        })
        .collect()
}

#[derive(Debug, Default, Deserialize)]
pub struct ObjectQuery {
    places: Option<u8>,
    with: Option<String>,
    prefix: Option<String>,
}

/// The levels that say where something is, as in `web/alarm-visuals.js`.
const PLACES: [&str; 4] = ["enterprise", "site", "area", "process_cell"];

pub fn objects(all: Vec<ObjectInfo>, q: &ObjectQuery, scope: &Scope) -> Vec<Shown<ObjectInfo>> {
    let mut path: Vec<String> = Vec::new();
    if let Some(with) = &q.with {
        let parents: HashMap<&str, Option<&str>> = all
            .iter()
            .map(|o| (o.name.as_str(), o.parent.as_deref()))
            .collect();
        let mut at = Some(with.as_str());
        while let Some(name) = at.filter(|_| path.len() < 32) {
            path.push(name.into());
            at = parents.get(name).copied().flatten();
        }
    }
    let mut list = scope.objects(all);
    list.retain(|Shown { row: o, .. }| {
        (q.places != Some(1) || PLACES.contains(&o.level.as_str()) || path.contains(&o.name))
            && q.prefix.as_ref().is_none_or(|p| o.name.starts_with(p))
    });
    list
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support;
    use serde_json::json;

    fn tag(name: &str, description: &str) -> TagInfo {
        TagInfo {
            name: name.into(),
            device: "PLC1".into(),
            address: "DB1.DBD0".into(),
            data_type: skipper_core::DataType::Real,
            writable: false,
            internal: false,
            sim_only: false,
            operate: None,
            historize: false,
            publish: false,
            parameter: false,
            text_list: None,
            sim_start: None,
            unit: None,
            description: description.into(),
            description_i18n: Default::default(),
            alarms: Vec::new(),
            role: None,
        }
    }

    fn names(query: serde_json::Value) -> Vec<String> {
        let mut tags = vec![
            tag("TA100100.Level", "Level of the tank"),
            tag("TA100100.CIP.Step", "Step"),
            tag("TA1001001.Level", ""),
            tag("PU100300.Run", "Pump of the TANK"),
            tag("PU100300.Delay", ""),
        ];
        tags[4].parameter = true;
        tags[3].operate = Some(skipper_model::Operate {
            entry: Some(Default::default()),
            ..Default::default()
        });
        let all = tags.into_iter().map(|t| (t.name.clone(), t)).collect();
        let st = test_support::state(String::new());
        let q: TagQuery = serde_json::from_value(query).unwrap_or_else(|e| panic!("{e}"));
        select(&all, &q, &Scope::of(&st, "engineer"))
            .into_iter()
            .map(|s| s.row.name)
            .collect()
    }

    #[test]
    fn everything_without_a_question() {
        assert_eq!(names(json!({})).len(), 5);
    }

    #[test]
    fn of_one_object() {
        assert_eq!(
            names(json!({ "object": "TA100100" })),
            ["TA100100.CIP.Step", "TA100100.Level"]
        );
        assert_eq!(
            names(json!({ "object": "TA100100.CIP" })),
            ["TA100100.CIP.Step"]
        );
    }

    #[test]
    fn text_and_pages() {
        assert_eq!(
            names(json!({ "q": " Tank " })),
            ["PU100300.Run", "TA100100.Level"]
        );
        // Parameters only when searched for.
        assert_eq!(names(json!({ "q": "" })).len(), 4);
        assert_eq!(names(json!({ "q": "delay" })), ["PU100300.Delay"]);
        assert_eq!(
            names(json!({ "q": "", "limit": 2 })),
            ["PU100300.Run", "TA100100.CIP.Step"]
        );
        assert_eq!(
            names(json!({ "q": "", "limit": 2, "after": "TA100100.CIP.Step" })),
            ["TA100100.Level", "TA1001001.Level"]
        );
    }

    #[test]
    fn parts_of_the_objects() {
        let object = |name: &str, level: &str, parent: Option<&str>| ObjectInfo {
            name: name.into(),
            template: String::new(),
            templates: Vec::new(),
            template_version: String::new(),
            version: String::new(),
            parent: parent.map(Into::into),
            level: level.into(),
            description: String::new(),
            description_i18n: Default::default(),
            activation: Default::default(),
            step_list: None,
        };
        let all = vec![
            object("Plant", "site", None),
            object("Intake", "area", Some("Plant")),
            object("TA100100", "unit", Some("Intake")),
            object("TA100100_CIP", "equipment_module", Some("TA100100")),
            object("TA100200", "unit", Some("Intake")),
        ];
        let st = test_support::state(String::new());
        let names = |query: serde_json::Value| -> Vec<String> {
            let q: ObjectQuery = serde_json::from_value(query).unwrap_or_else(|e| panic!("{e}"));
            objects(all.clone(), &q, &Scope::of(&st, "engineer"))
                .into_iter()
                .map(|s| s.row.name)
                .collect()
        };
        assert_eq!(names(json!({})).len(), 5);
        assert_eq!(names(json!({ "places": 1 })), ["Plant", "Intake"]);
        assert_eq!(
            names(json!({ "places": 1, "with": "TA100100_CIP" })),
            ["Plant", "Intake", "TA100100", "TA100100_CIP"]
        );
        assert_eq!(names(json!({ "prefix": "TA100100_" })), ["TA100100_CIP"]);
    }

    #[test]
    fn manual_entry() {
        assert_eq!(names(json!({ "entry": 1 })), ["PU100300.Run"]);
    }
}

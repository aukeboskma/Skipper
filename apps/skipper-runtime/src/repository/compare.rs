//! What differs between the repository and the environment, and which side changed.
//!
//! `known` holds the content at the last moment that both sides were the same. With it a
//! change in the repository can be told from work that somebody did in the environment, and
//! an object that the repository dropped from one that was only ever here.

use super::content::{Hashes, Key, Kind, There};
use crate::hmi::DocKind;
use serde::Serialize;
use skipper_model::deploy::Model;
use skipper_model::Instance;
use std::collections::{BTreeSet, HashMap};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// Only in the repository.
    New,
    /// Only in the repository, and it was here before.
    DeletedHere,
    /// Different, changed in the repository only.
    ChangedThere,
    /// Different, changed in this environment only.
    ChangedHere,
    ChangedBoth,
    /// Different, and never seen the same, so nobody knows who changed it.
    Different,
    /// The repository had it and does not have it any more.
    Removed,
    /// The repository never had it.
    OnlyHere,
}

#[derive(Debug, Clone, Serialize)]
pub struct Item {
    pub kind: Kind,
    pub name: String,
    pub state: State,
    /// Where an object is in the plant: `Area/Unit/TA100100`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// What saving it would change, in words.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub details: Vec<String>,
    /// Who has it checked out here.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user: Option<String>,
    /// What it was here, to see before pulling that nobody changed it since.
    #[serde(skip)]
    pub here: Option<String>,
}

/// `None`: the same on both sides.
fn state(there: Option<&String>, here: Option<&String>, known: Option<&String>) -> Option<State> {
    Some(match (there, here) {
        (None, None) => return None,
        (Some(t), Some(h)) if t == h => return None,
        (Some(_), None) if known.is_some() => State::DeletedHere,
        (Some(_), None) => State::New,
        (None, Some(_)) if known.is_some() => State::Removed,
        (None, Some(_)) => State::OnlyHere,
        (Some(_), Some(_)) if known.is_none() => State::Different,
        (Some(_), h) if known == h => State::ChangedThere,
        (t, Some(_)) if known == t => State::ChangedHere,
        _ => State::ChangedBoth,
    })
}

/// (the differences, how many are the same)
pub fn compare(there: &Hashes, here: &Hashes, known: &HashMap<Key, String>) -> (Vec<Item>, Hashes) {
    let (mut items, mut same) = (Vec::new(), Hashes::new());
    let keys: BTreeSet<&Key> = there.keys().chain(here.keys()).collect();
    for key in keys {
        let h = here.get(key);
        match state(there.get(key), h, known.get(key)) {
            Some(state) => items.push(Item {
                kind: key.0,
                name: key.1.clone(),
                state,
                path: None,
                details: Vec::new(),
                user: None,
                here: h.cloned(),
            }),
            None => {
                same.extend(h.map(|h| (key.clone(), h.clone())));
            }
        }
    }
    (items, same)
}

/// Fills in where the objects are: as the repository has it, or else this environment.
pub fn paths(items: &mut [Item], there: &Model, here: &Model) {
    let mut parents: HashMap<&str, Option<&str>> = HashMap::new();
    for i in here.instances.iter().chain(&there.instances) {
        parents.insert(&i.name, i.parent.as_deref());
    }
    for item in items.iter_mut().filter(|i| i.kind == Kind::Instance) {
        let mut path = vec![item.name.as_str()];
        let mut at = parents.get(item.name.as_str()).copied().flatten();
        while let Some(p) = at.filter(|p| !path.contains(p)) {
            path.push(p);
            at = parents.get(p).copied().flatten();
        }
        path.reverse();
        item.path = Some(path.join("/"));
    }
}

/// `wanted`, and what those need from the repository that this environment does not have: the
/// objects above them, their templates and PLC, the texts of those, and the symbols on a
/// display (`symbols`).
pub fn with_needs(
    wanted: &BTreeSet<Key>,
    there: &There,
    here: &Hashes,
    symbols: &HashMap<Key, Vec<String>>,
) -> BTreeSet<Key> {
    let instances: HashMap<&str, &Instance> = there
        .model
        .instances
        .iter()
        .map(|i| (i.name.as_str(), i))
        .collect();
    let parents: HashMap<&str, Option<&str>> = there
        .model
        .templates
        .iter()
        .map(|t| (t.name.as_str(), t.parent.as_deref()))
        .collect();
    let mut lists: HashMap<&str, Vec<&str>> = HashMap::new();
    for t in &there.model.templates {
        let of = t.attributes.iter().filter_map(|a| a.text_list.as_deref());
        lists.insert(&t.name, of.collect());
    }
    let mut out = BTreeSet::new();
    let mut todo: Vec<Key> = wanted.iter().cloned().collect();
    while let Some(key) = todo.pop() {
        if !out.insert(key.clone()) {
            continue;
        }
        let mut need = |kind: Kind, name: Option<&str>| {
            let Some(name) = name else { return };
            let k = (kind, name.to_string());
            if there.hashes.contains_key(&k) && !here.contains_key(&k) {
                todo.push(k);
            }
        };
        let name = key.1.as_str();
        match key.0 {
            Kind::Template => {
                need(Kind::Template, parents.get(name).copied().flatten());
                // Its step texts, and the lists that its attributes refer to.
                need(Kind::TextList, Some(name));
                for l in lists.get(name).into_iter().flatten() {
                    need(Kind::TextList, Some(l));
                }
            }
            Kind::Instance => {
                if let Some(i) = instances.get(name) {
                    need(Kind::Instance, i.parent.as_deref());
                    need(Kind::Template, Some(&i.template));
                    need(Kind::Device, i.device.as_deref());
                    // Its own step texts, and lists other than those of the template.
                    need(Kind::TextList, Some(name));
                    for o in i.overrides.values() {
                        need(Kind::TextList, o.text_list.as_deref());
                    }
                }
            }
            _ => {
                for s in symbols.get(&key).into_iter().flatten() {
                    need(Kind::Symbol, Some(s));
                }
            }
        }
    }
    out
}

/// The symbols that a display uses, by name.
pub fn symbols_in(kind: DocKind, doc: &serde_json::Value) -> Vec<String> {
    if kind != DocKind::Display {
        return Vec::new();
    }
    let elements = doc.get("elements").and_then(|e| e.as_array());
    let mut names: Vec<String> = elements
        .into_iter()
        .flatten()
        .filter_map(|e| e.get("symbol")?.as_str().map(String::from))
        .collect();
    names.sort_unstable();
    names.dedup();
    names
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn who_changed_it() {
        let s = |x: &str| (!x.is_empty()).then(|| x.to_string());
        for (there, here, known, want) in [
            ("a", "a", "", None),
            ("a", "a", "b", None),
            ("a", "", "", Some(State::New)),
            ("a", "", "a", Some(State::DeletedHere)),
            ("", "a", "", Some(State::OnlyHere)),
            ("", "a", "a", Some(State::Removed)),
            ("a", "b", "", Some(State::Different)),
            ("a", "b", "b", Some(State::ChangedThere)),
            ("a", "b", "a", Some(State::ChangedHere)),
            ("a", "b", "c", Some(State::ChangedBoth)),
        ] {
            let got = state(s(there).as_ref(), s(here).as_ref(), s(known).as_ref());
            assert_eq!(got, want, "{there}/{here}/{known}");
        }
    }

    fn model() -> Model {
        serde_json::from_value(json!({
            "templates": [
                {"name": "Base", "version": "1.0.0", "level": "unit", "attributes": []},
                {"name": "Tank", "version": "1.0.0", "level": "unit", "parent": "Base", "attributes": []}
            ],
            "instances": [
                {"name": "Area1", "version": "1.0.0", "template": "Base"},
                {"name": "TA100100", "version": "1.0.0", "template": "Tank", "parent": "Area1", "device": "PLC1"}
            ],
            "devices": [{"name": "PLC1", "kind": "s7", "address": "192.0.2.1"}]
        }))
        .unwrap_or_else(|e| panic!("{e}"))
    }

    #[test]
    fn an_object_brings_what_it_needs() {
        let model = model();
        let hashes = super::super::content::hashes_of(&model);
        let there = There {
            model,
            hashes: hashes.clone(),
            ..Default::default()
        };
        let one = BTreeSet::from([(Kind::Instance, "TA100100".to_string())]);
        let all = with_needs(&one, &there, &Hashes::new(), &HashMap::new());
        assert_eq!(all, hashes.keys().cloned().collect());
        // What is here already stays as it is.
        assert_eq!(with_needs(&one, &there, &hashes, &HashMap::new()), one);
    }

    #[test]
    fn a_path_shows_where_an_object_is() {
        let model = model();
        let hashes = super::super::content::hashes_of(&model);
        let (mut items, _) = compare(&hashes, &Hashes::new(), &HashMap::new());
        paths(&mut items, &model, &Model::default());
        let i = items.iter().find(|i| i.name == "TA100100").expect("item");
        assert_eq!(i.path.as_deref(), Some("Area1/TA100100"));
    }

    #[test]
    fn symbols_of_a_display() {
        let d = json!({"elements": [{"symbol": "B"}, {"symbol": "A"}, {"symbol": "B"}, {"x": 1}]});
        assert_eq!(symbols_in(DocKind::Display, &d), ["A", "B"]);
    }
}

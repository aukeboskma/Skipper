//! The activation matrix of a program: which valves and motors are on in which step.
//!
//! It is documentation for the operator and the technical service, shown next to the steps of
//! a unit. Skipper switches nothing with it; the program in the PLC does that. It is stored on
//! the object, so it has versions and goes along with a deployment, an export and git.

use crate::object::Instance;
use crate::resolve::ModelError;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

/// Per attribute with a step number (`StepNo`, `Fill_StepNo`) the devices, in the order in
/// which a screen shows them.
pub type Activation = BTreeMap<String, Vec<Activated>>;

/// One valve or motor.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Activated {
    /// The object (`PV100101`), or a BOOL tag (`TA100100.InletOpen`).
    pub tag: String,
    /// On in these steps.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub on: Vec<i32>,
    /// On in these steps only sometimes: it depends on the route or on a condition.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sometimes: Vec<i32>,
}

/// `attributes`: the names of the attributes of the object.
pub(crate) fn validate(inst: &Instance, attributes: &HashSet<String>) -> Result<(), ModelError> {
    for (attribute, rows) in &inst.activation {
        let wrong = |msg: String| ModelError::Io {
            instance: inst.name.clone(),
            attribute: attribute.clone(),
            msg: format!("activation matrix: {msg}"),
        };
        if !attributes.contains(attribute) {
            return Err(wrong("there is no such attribute".into()));
        }
        let mut seen = HashSet::new();
        for r in rows {
            if r.tag.trim().is_empty() {
                return Err(wrong("a valve or motor has no tag".into()));
            }
            if !seen.insert(r.tag.as_str()) {
                return Err(wrong(format!("`{}` is in it twice", r.tag)));
            }
            if let Some(n) = r.on.iter().find(|n| r.sometimes.contains(n)) {
                return Err(wrong(format!(
                    "`{}` is both on and sometimes on in step {n}",
                    r.tag
                )));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resolve::tests::{library, plant};
    use crate::resolve::{resolve_instance, Resolver};
    use crate::versioning::instance_change;
    use skipper_core::version::ChangeKind;

    fn with(attribute: &str, rows: serde_json::Value) -> Result<(), String> {
        let (t, mut i) = (library(), plant());
        let rows = serde_json::from_value(rows).map_err(|e| e.to_string())?;
        i[2].activation.insert(attribute.into(), rows);
        let r = Resolver::new(&t, &i).map_err(|e| e.to_string())?;
        resolve_instance(&r, &i[2])
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    #[test]
    fn wrong_matrices_are_refused() {
        let attribute = library()[2].attributes[0].name.clone();
        let check = |rows| with(&attribute, rows);
        assert_eq!(
            check(serde_json::json!([{"tag": "PV1", "on": [1], "sometimes": [2]}, {"tag": "PV2"}])),
            Ok(())
        );
        for (rows, part) in [
            (serde_json::json!([{"tag": " "}]), "no tag"),
            (serde_json::json!([{"tag": "PV1"}, {"tag": "PV1"}]), "twice"),
            (
                serde_json::json!([{"tag": "PV1", "on": [1, 2], "sometimes": [2]}]),
                "step 2",
            ),
        ] {
            assert!(check(rows).is_err_and(|e| e.contains(part)), "{part}");
        }
        assert!(with("Nothing", serde_json::json!([])).is_err());
    }

    #[test]
    fn a_change_is_a_patch() {
        let (t, i) = (library(), plant());
        let r = Resolver::new(&t, &i).unwrap_or_else(|e| panic!("{e}"));
        let tags = resolve_instance(&r, &i[2]).unwrap_or_default();
        let mut new = i[2].clone();
        new.activation
            .insert("Running".into(), vec![Activated::default()]);
        let c = instance_change(&i[2], &tags, &new, &tags);
        assert_eq!(c.map(|c| c.kind), Some(ChangeKind::Patch));
        // An object without a matrix looks as before in a file and in git.
        let plain = serde_json::to_string(&i[2]).unwrap_or_default();
        assert!(!plain.contains("activation"));
    }
}

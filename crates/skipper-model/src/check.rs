//! Whether a model is right.
//!
//! A plant has over ten thousand objects with hundreds of thousands of tags, and an engineer
//! saves one of them at a time. [`check`] therefore takes a model that passed before. What
//! follows from an object itself, its templates and the devices needs no second look when
//! none of those changed. Everything that depends on *other* objects is looked at every time:
//! the place in the hierarchy, scripts started by a tag of another object, and formulas.
//! The answer is the same as without a known model, only sooner.

use crate::address::AddressKind;
use crate::deploy::Model;
use crate::object::{Device, Instance, Template, Trigger};
use crate::resolve::{resolve_instance, ModelError, ResolvedTag, Resolver};
use crate::runtime::{check_device, device_kinds};
use std::collections::{BTreeSet, HashMap, HashSet};

/// From this many objects on, the work is spread over cores.
const SPREAD_FROM: usize = 1000;
const MAX_THREADS: usize = 4;

/// Everything that is wrong with `model`. `known` is a model that passed this check, in this
/// version of the program.
pub fn check(model: &Model, known: Option<&Model>) -> Result<(), Vec<ModelError>> {
    let r = Resolver::new(&model.templates, &model.instances).map_err(|e| vec![e])?;
    run(&r, &model.devices, known)
}

/// Templates that are as they were, with everything above them. What an object gets from
/// such a template is the same as before.
pub fn unchanged_templates<'a>(
    old: &[Template],
    new: impl IntoIterator<Item = &'a Template>,
) -> HashSet<&'a str> {
    let old: HashMap<&str, &Template> = old.iter().map(|t| (t.name.as_str(), t)).collect();
    let new: HashMap<&str, &Template> = new.into_iter().map(|t| (t.name.as_str(), t)).collect();
    let same: HashMap<&str, &Template> = new
        .into_iter()
        .filter(|(name, t)| old.get(name) == Some(t))
        .collect();
    same.keys()
        .copied()
        .filter(|name| {
            let mut at = same.get(name);
            // No chain is longer than the number of templates, unless it is a circle.
            for _ in 0..=same.len() {
                match at.map(|t| t.parent.as_deref()) {
                    None => return false,
                    Some(None) => return true,
                    Some(Some(parent)) => at = same.get(parent),
                }
            }
            false
        })
        .collect()
}

pub(crate) fn run(
    r: &Resolver<'_>,
    devices: &[Device],
    known: Option<&Model>,
) -> Result<(), Vec<ModelError>> {
    let mut instances: Vec<&Instance> = r.instances().collect();
    instances.sort_by(|a, b| a.name.cmp(&b.name));
    let mut templates: Vec<&Template> = r.templates().collect();
    templates.sort_by(|a, b| a.name.cmp(&b.name));

    let known = known.filter(|k| k.devices == devices).map(|k| {
        let before: HashMap<&str, &Instance> =
            k.instances.iter().map(|i| (i.name.as_str(), i)).collect();
        (
            before,
            unchanged_templates(&k.templates, templates.iter().copied()),
        )
    });
    // Objects with whether they themselves need a look.
    let work: Vec<(&Instance, bool)> = instances
        .iter()
        .map(|i| {
            let same = known.as_ref().is_some_and(|(before, templates)| {
                templates.contains(i.template.as_str()) && before.get(i.name.as_str()) == Some(i)
            });
            (*i, !same)
        })
        .collect();

    let kinds = device_kinds(devices);
    let part = |work: &[(&Instance, bool)]| {
        let mut found = Found::default();
        for (inst, changed) in work {
            found.look(r, devices, &kinds, inst, *changed);
        }
        found
    };
    let threads = match work.iter().filter(|w| w.1).count() < SPREAD_FROM {
        true => 1,
        // One core stays free for the PLCs.
        false => std::thread::available_parallelism()
            .map_or(1, |n| n.get() - 1)
            .clamp(1, MAX_THREADS),
    };
    let found = if threads == 1 {
        part(&work)
    } else {
        std::thread::scope(|s| {
            let parts: Vec<_> = work
                .chunks(work.len().div_ceil(threads))
                .map(|w| s.spawn(|| part(w)))
                .collect();
            let mut all = Found::default();
            for p in parts {
                let p = p.join().unwrap_or_else(|e| std::panic::resume_unwind(e));
                all.errors.extend(p.errors);
                all.devices.extend(p.devices);
            }
            all
        })
    };

    let mut errors = found.errors;
    errors.extend(crate::script::check(templates.iter().copied()));
    for t in &templates {
        for a in t.attributes.iter().filter(|a| a.calc.is_some()) {
            let (_, params) = r.effective(&t.name).map_err(|e| vec![e])?;
            if let Some(Err(msg)) = a.calc.as_ref().map(|c| c.check_template(a, &params)) {
                errors.push(ModelError::Calc {
                    template: t.name.clone(),
                    attribute: a.name.clone(),
                    msg,
                });
            }
        }
    }
    if errors.is_empty() {
        errors = crate::calc::check(&formula_tags(r, &instances).map_err(|e| vec![e])?);
    }
    if errors.is_empty() {
        errors = found.devices;
    }
    match errors.is_empty() {
        true => Ok(()),
        false => Err(errors),
    }
}

#[derive(Default)]
struct Found {
    errors: Vec<ModelError>,
    /// Only told when nothing else is wrong.
    devices: Vec<ModelError>,
}

impl Found {
    fn look(
        &mut self,
        r: &Resolver<'_>,
        devices: &[Device],
        kinds: &HashMap<&str, AddressKind>,
        inst: &Instance,
        changed: bool,
    ) {
        self.errors.extend(r.check_hierarchy(inst).err());
        if !changed {
            if starts_on_others(r, inst) {
                self.errors.extend(r.scripts(inst).err());
            }
            return;
        }
        match resolve_instance(r, inst) {
            Err(e) => self.errors.push(e),
            Ok(tags) => {
                self.errors.extend(r.scripts(inst).err());
                self.errors.extend(r.batch_tags(inst).err());
                self.devices
                    .extend(tags.iter().filter_map(|t| check_device(devices, kinds, t)));
            }
        }
    }
}

/// Whether a script of this object starts on a tag that is named in full: that may be one of
/// another object, which can be gone.
fn starts_on_others(r: &Resolver<'_>, inst: &Instance) -> bool {
    r.inherited(&inst.template).is_ok_and(|t| {
        t.scripts
            .iter()
            .any(|s| matches!(&s.trigger, Trigger::Change { attribute } if attribute.contains('.')))
    })
}

/// The tags that matter to the formulas, sorted by name: those of the objects with a formula
/// and of the objects that a formula names.
fn formula_tags(r: &Resolver<'_>, instances: &[&Instance]) -> Result<Vec<ResolvedTag>, ModelError> {
    let mut tags = Vec::new();
    let mut done = BTreeSet::new();
    for i in instances {
        let calculates = i.overrides.values().any(|o| o.calc.is_some())
            || (r.inherited(&i.template)?.attributes.iter()).any(|a| a.calc.is_some());
        if calculates {
            tags.extend(resolve_instance(r, i)?);
            done.insert(i.name.clone());
        }
    }
    let named: BTreeSet<String> = tags
        .iter()
        .filter_map(crate::calc::formula)
        .flat_map(|f| f.tags().to_vec())
        // The name of an object has no dot.
        .filter_map(|n| Some(n.split_once('.')?.0.to_string()))
        .collect();
    for i in named.difference(&done).filter_map(|n| r.instance(n)) {
        tags.extend(resolve_instance(r, i)?);
    }
    tags.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(tags)
}

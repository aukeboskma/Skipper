//! The activation matrix in the file of the demo is what this PLC does: a program switches a
//! device on only in the steps where the matrix has it. So what the screens show is right.

use super::Plant;
use skipper_model::Instance;
use std::collections::{BTreeMap, BTreeSet};

/// Per device the programs and their steps.
pub(super) type Matrix = BTreeMap<String, Vec<(String, BTreeSet<i32>)>>;

pub(super) fn matrix(instances: &[Instance]) -> Matrix {
    let mut result = Matrix::new();
    for i in instances {
        for row in i.activation.get("StepNo").into_iter().flatten() {
            let steps = row.on.iter().chain(&row.sometimes).copied().collect();
            let programs = result.entry(row.tag.clone()).or_default();
            programs.push((i.name.clone(), steps));
        }
    }
    result
}

impl Plant {
    pub fn follow_matrix(&mut self) {
        for (name, device) in &mut self.devices {
            let Some(programs) = self.matrix.get(name) else {
                continue;
            };
            device.wanted &= programs.iter().any(|(program, steps)| {
                self.programs
                    .get(program)
                    .is_some_and(|ph| ph.active() && steps.contains(&i32::from(ph.steps[ph.index])))
            });
        }
    }
}

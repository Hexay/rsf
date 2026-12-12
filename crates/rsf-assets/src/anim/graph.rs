//! A compiled AnimatorController as the interpreter runs it: owned layers and state machines,
//! the parameter table, and each clip's length (the caller loads the clips).

use super::params::{ParamKind, ParamValue};
use crate::typed::{AnimatorController, BlendNode, State, StateMachine};

#[derive(Debug, Clone, PartialEq)]
pub struct Graph {
    pub name: String,
    pub layers: Vec<LayerDef>,
    /// (name CRC32, kind, default).
    pub params: Vec<(u32, ParamKind, ParamValue)>,
    /// Per controller clip index, its length in seconds (0 = unknown: the leaf is skipped).
    pub clip_lengths: Vec<f32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LayerDef {
    pub machine: StateMachine,
    pub default_weight: f32,
    /// 0 override, 1 additive (not blended: the interpreter treats it as override).
    pub blending_mode: i32,
}

impl Graph {
    pub fn from_typed(ctl: &AnimatorController<'_>, clip_lengths: Vec<f32>) -> Self {
        let layers = ctl
            .layers
            .iter()
            .filter_map(|l| {
                Some(LayerDef {
                    machine: ctl.state_machines.get(l.state_machine as usize)?.clone(),
                    default_weight: l.default_weight,
                    blending_mode: l.blending_mode,
                })
            })
            .collect();
        let d = &ctl.defaults;
        let params = ctl
            .values
            .iter()
            .filter_map(|v| {
                let i = v.index as usize;
                let kind = ParamKind::from_unity(v.kind)?;
                let value = match kind {
                    ParamKind::Float => ParamValue::Float(d.floats.get(i).copied().unwrap_or(0.0)),
                    ParamKind::Int => ParamValue::Int(d.ints.get(i).copied().unwrap_or(0)),
                    ParamKind::Bool => ParamValue::Bool(d.bools.get(i).copied().unwrap_or(false)),
                    ParamKind::Trigger => ParamValue::Bool(false),
                };
                Some((v.id, kind, value))
            })
            .collect();
        Self {
            name: ctl.name.to_string(),
            layers,
            params,
            clip_lengths,
        }
    }

    /// The state a script names by `Animator.StringToHash`: its name or its full path.
    pub fn find_state(&self, layer: usize, hash: u32) -> Option<usize> {
        let states = &self.layers.get(layer)?.machine.states;
        let by = |f: fn(&State) -> u32| states.iter().position(|s| f(s) == hash);
        by(|s| s.name_id).or_else(|| by(|s| s.full_path_id))
    }

    pub fn state(&self, layer: usize, state: usize) -> &State {
        &self.layers[layer].machine.states[state]
    }

    /// The state's blend tree for layer 0 of its synchronized set; None = an empty state.
    pub fn tree(&self, layer: usize, state: usize) -> Option<&[BlendNode]> {
        let s = self.state(layer, state);
        let i = usize::try_from(*s.blend_tree_index.first()?).ok()?;
        s.blend_trees.get(i).map(Vec::as_slice)
    }
}

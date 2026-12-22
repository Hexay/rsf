//! A navigator vector's `AStarGraph` nodes: recorded as `{"pos"}`, a node is its index among those met.

use rsf_ai::math::V3;
use serde_json::Value;

use super::value::{v3, v3_val};

pub const STACK: &str = "currentAStarPath.*.Position";
pub const TARGET: &str = "targetNode.Position";

#[derive(Default)]
pub struct Nodes(Vec<V3>);

impl Nodes {
    pub fn index(&mut self, p: V3) -> usize {
        self.0.iter().position(|n| *n == p).unwrap_or_else(|| {
            self.0.push(p);
            self.0.len() - 1
        })
    }

    pub fn at(&self, i: usize) -> V3 {
        self.0[i]
    }

    /// A recorded path stack (top first), top last.
    pub fn stack(&mut self, v: Option<&Value>) -> Option<Vec<usize>> {
        Some(v?.as_array()?.iter().rev().filter_map(v3).map(|p| self.index(p)).collect())
    }

    pub fn stack_val(&self, s: Option<&Vec<usize>>) -> Value {
        s.map_or(Value::Null, |s| s.iter().rev().map(|&i| v3_val(self.at(i))).collect())
    }
}

pub fn pos(v: &Value) -> Option<V3> {
    v.get("pos").and_then(v3)
}

pub fn val(p: V3) -> Value {
    serde_json::json!({ "pos": v3_val(p) })
}

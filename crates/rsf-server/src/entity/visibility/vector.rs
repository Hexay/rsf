//! `NetworkVisibilityGrid` as a method's `this`: the grid built from its recorded settings. A
//! setting the method reaches (`#[methods]` reads; all without them) must be recorded; others keep
//! [`VisGridSettings::default`]. `_layers` are unrecorded, built from the sizes.

use rsf_vectors::reason;
use serde_json::Value;

use super::VisibilityGrid;
use crate::truth::vis_grid::{FIELDS, VisGridSettings};
use crate::vector::{Cx, FromProbe, FromValue};

impl FromProbe for VisibilityGrid {
    fn from_probe(cx: &mut Cx, _: &str) -> Result<Self, String> {
        let node = cx.this_node().filter(|n| n.ty == "NetworkVisibilityGrid").ok_or("this: no NetworkVisibilityGrid node")?;
        let reached = |ours: &str| cx.reads.is_none_or(|r| r.contains(&ours));
        let mut s = VisGridSettings::default();
        for &(field, ours) in &FIELDS {
            let Some(v): Option<&Value> = node.v.get(field) else {
                if reached(ours) {
                    return Err(reason::unrecorded(format!("NetworkVisibilityGrid.{field}")));
                }
                continue;
            };
            let got = f32::from_value(v).ok_or_else(|| format!("NetworkVisibilityGrid.{field}: can't decode {v}"))?;
            s.set(field, got)?;
        }
        Ok(Self::new(&s))
    }
}

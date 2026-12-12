//! The `BiomeVisuals` pre-pass over a prefab's active GameObjects: the collider walk is a stack DFS
//! that visits later siblings first, so a variant can come before the component naming it.

use std::collections::HashSet;

use rsf_assets::Value;

use super::Trs;
use super::biome_visuals::SwitchWalk;
use super::components::{CLASS_GAMEOBJECT, CLASS_MONOBEHAVIOUR, CLASS_RECT_TRANSFORM, CLASS_TRANSFORM, trs};
use super::walk::{Site, Sources};

const MAX_DEPTH: usize = 24;

impl Sources<'_> {
    /// Every enabled `BiomeVisuals` under `root` outside inactive subtrees, with its slots.
    pub(super) fn biome_switches(&self, root: Site) -> SwitchWalk {
        let mut switches = SwitchWalk::default();
        let mut stack: Vec<(i64, Vec<Trs>, usize)> = vec![(root.path_id(), Vec::new(), 0)];
        let mut seen = HashSet::new();
        while let Some((id, chain, depth)) = stack.pop() {
            if depth > MAX_DEPTH || !seen.insert(id) {
                continue;
            }
            let Some((CLASS_GAMEOBJECT, go)) = self.read(root.with_path_id(id)) else { continue };
            if depth > 0 && go.get("m_IsActive").and_then(Value::as_i64).unwrap_or(1) == 0 {
                continue;
            }
            let components = go.get("m_Component").and_then(Value::as_array).unwrap_or(&[]);
            let mut own_chain = chain;
            let mut children = Vec::new();
            for comp in components.iter().filter_map(|e| match e.get("component") {
                Some(Value::Pptr(0, c)) => Some(*c),
                _ => None,
            }) {
                let Some((class, v)) = self.read(root.with_path_id(comp)) else { continue };
                match class {
                    CLASS_TRANSFORM | CLASS_RECT_TRANSFORM => {
                        if depth > 0 {
                            own_chain.push(trs(&v));
                        }
                        for child in v.get("m_Children").and_then(Value::as_array).unwrap_or(&[]) {
                            let Value::Pptr(0, t) = child else { continue };
                            if let Some((_, tv)) = self.read(root.with_path_id(*t))
                                && let Some(Value::Pptr(0, go)) = tv.get("m_GameObject")
                            {
                                children.push(*go);
                            }
                        }
                    }
                    CLASS_MONOBEHAVIOUR => switches.note(&v, &own_chain),
                    _ => {}
                }
            }
            // pre-order, siblings in `m_Children` order: the order their OnEnables wake variants (pxorder truth)
            stack.extend(children.into_iter().rev().map(|c| (c, own_chain.clone(), depth + 1)));
        }
        switches
    }
}

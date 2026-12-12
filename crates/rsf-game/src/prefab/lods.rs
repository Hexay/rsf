//! Resolves the LOD components a walk found into [`LodSpec`]s over node/draw targets, adds the
//! extra draws MeshLOD states need, and decides what renderers no component claims do: a
//! disabled renderer stays off, and a `*LOD<n>` (n > 0) subtree is skipped (the name heuristic
//! is only the fallback). See `rsf_assets::lod` for the component semantics.

use super::walk::{Key, Walker};
use super::{LodKind, LodSpec, Scaling, Shadows, Target};
use crate::convert;
use bevy::prelude::Vec3;
use rsf_assets::lod::{DistanceMode, Lod, RendererQuality};
use rsf_assets::{AssetRef, SectionId};
use std::collections::HashMap;

pub(super) fn resolve(w: &mut Walker<'_>) {
    if w.everything {
        return;
    }
    let found = std::mem::take(&mut w.found);
    let mut by_key: HashMap<Key, usize> = HashMap::new();
    let mut masters: Vec<(usize, SectionId, Vec<AssetRef>)> = Vec::new();
    for f in &found {
        let at = |v: Vec3| (f.node, v);
        let scaling = scaling_of(&f.lod);
        let (mode, kind, (node, offset), source) = match &f.lod {
            Lod::Renderers { mode, states, .. } => {
                let levels = states
                    .iter()
                    .map(|(d, r)| (*d, r.map_or_else(Vec::new, |r| renderer(w, f.section, r))))
                    .collect();
                let kind = LodKind::Distance(levels);
                let source = match scaling {
                    Scaling::Tree => "TreeLOD",
                    _ => "RendererLOD",
                };
                (*mode, kind, at(Vec3::ZERO), source)
            }
            Lod::Meshes { mode, states } => {
                let levels = mesh_states(w, f.node, states);
                (*mode, LodKind::Distance(levels), at(Vec3::ZERO), "MeshLOD")
            }
            Lod::Cull { mode, distance } => {
                let draws = base_draws(w, f.node);
                let levels = vec![(0.0, draws), (*distance, Vec::new())];
                (*mode, LodKind::Distance(levels), at(Vec3::ZERO), "MeshCull")
            }
            Lod::GameObject {
                mode,
                distance,
                target,
            } => {
                let Some(n) =
                    key_of(w, f.section, *target).and_then(|k| w.gameobjects.get(&k).copied())
                else {
                    continue;
                };
                let levels = vec![(0.0, vec![Target::Node(n)]), (*distance, Vec::new())];
                (
                    *mode,
                    LodKind::Distance(levels),
                    at(Vec3::ZERO),
                    "GameObjectLOD",
                )
            }
            Lod::Group {
                size,
                reference,
                levels,
            } => {
                let levels = levels
                    .iter()
                    .map(|(h, rs)| {
                        (
                            *h,
                            rs.iter().flat_map(|r| renderer(w, f.section, *r)).collect(),
                        )
                    })
                    .collect();
                let kind = LodKind::ScreenHeight {
                    size: *size,
                    levels,
                };
                let offset = Vec3::from_array(convert::position(*reference));
                (DistanceMode::Xyz, kind, at(offset), "LODGroup")
            }
            Lod::Master {
                mode,
                distance,
                replacement,
                children,
                center,
            } => {
                masters.push((w.def.lods.len(), f.section, children.clone()));
                let kind = LodKind::Master {
                    distance: *distance,
                    replacement: renderer(w, f.section, *replacement),
                    children: Vec::new(),
                };
                let offset = Vec3::from_array(convert::position(*center));
                (*mode, kind, at(offset), "LODMasterMesh")
            }
        };
        by_key.insert(f.key, w.def.lods.len());
        w.def.lods.push(LodSpec {
            node,
            offset,
            mode,
            kind,
            scaling,
            source,
        });
    }
    for (i, section, children) in masters {
        let resolved: Vec<usize> = children
            .iter()
            .filter_map(|c| key_of(w, section, *c).and_then(|k| by_key.get(&k).copied()))
            .collect();
        if let LodKind::Master { children, .. } = &mut w.def.lods[i].kind {
            *children = resolved;
        }
    }
    mark_controlled(w);
    skip_unclaimed(w);
}

fn scaling_of(lod: &Lod) -> Scaling {
    match lod {
        Lod::Renderers { quality, .. } => match quality {
            RendererQuality::Mesh { min_multiplier } => Scaling::Renderer(*min_multiplier),
            RendererQuality::Tree => Scaling::Tree,
        },
        Lod::Meshes { .. } => Scaling::Mesh,
        Lod::Cull { .. } | Lod::Master { .. } => Scaling::Grow,
        Lod::GameObject { .. } => Scaling::Fixed,
        Lod::Group { .. } => Scaling::Bias,
    }
}

fn key_of(w: &Walker<'_>, section: SectionId, r: AssetRef) -> Option<Key> {
    let at = w.st.db.res.resolve(section, r).ok()??;
    Some((at.section, at.object.path_id))
}

/// The base draws of the node whose MeshRenderer `r` is.
fn renderer(w: &Walker<'_>, section: SectionId, r: AssetRef) -> Vec<Target> {
    key_of(w, section, r)
        .and_then(|k| w.renderers.get(&k).copied())
        .map_or_else(Vec::new, |n| base_draws(w, n))
}

fn base_draws(w: &Walker<'_>, node: usize) -> Vec<Target> {
    let n = w.infos.get(&node).map_or(0, |i| i.base_draws);
    (0..n).map(|d| Target::Draw(node, d)).collect()
}

/// MeshLOD: state meshes equal to the MeshFilter's reuse its draws; others get draws of their
/// own on the same node, under the same materials.
fn mesh_states(
    w: &mut Walker<'_>,
    node: usize,
    states: &[(f32, Option<AssetRef>, bool)],
) -> Vec<(f32, Vec<Target>)> {
    let Some((section, materials, shadows, filter_mesh)) = w
        .infos
        .get(&node)
        .map(|i| (i.section, i.materials.clone(), i.shadows, i.mesh))
    else {
        w.def.warnings.push(format!(
            "MeshLOD on {} without a renderer",
            w.def.nodes[node].name
        ));
        return Vec::new();
    };
    let mut levels = Vec::new();
    for (distance, mesh, no_shadows) in states {
        let shadows = if *no_shadows { Shadows::Off } else { shadows };
        let Some(at) = mesh.and_then(|m| w.st.db.res.resolve(section, m).ok().flatten()) else {
            levels.push((*distance, Vec::new()));
            continue;
        };
        if Some((at.section, at.object.path_id)) == filter_mesh && !*no_shadows {
            levels.push((*distance, base_draws(w, node)));
            continue;
        }
        let targets = match w.draws_for(section, at, &materials, shadows, false) {
            Ok((draws, _, _)) => {
                let first = w.def.nodes[node].draws.len();
                w.def.nodes[node].draws.extend(draws);
                (first..w.def.nodes[node].draws.len())
                    .map(|d| Target::Draw(node, d))
                    .collect()
            }
            Err(e) => {
                w.def.warnings.push(format!("MeshLOD state: {e}"));
                Vec::new()
            }
        };
        levels.push((*distance, targets));
    }
    // The filter's own draws belong to the component even when no state reuses them.
    for d in 0..w.infos.get(&node).map_or(0, |i| i.base_draws) {
        w.def.nodes[node].draws[d].lod_controlled = true;
    }
    levels
}

fn mark_controlled(w: &mut Walker<'_>) {
    let mut draws: Vec<(usize, usize)> = Vec::new();
    for spec in &w.def.lods {
        let mut push = |t: &Target| {
            if let Target::Draw(n, d) = t {
                draws.push((*n, *d));
            }
        };
        match &spec.kind {
            LodKind::Distance(levels) | LodKind::ScreenHeight { levels, .. } => {
                levels.iter().flat_map(|(_, t)| t).for_each(&mut push)
            }
            LodKind::Master { replacement, .. } => replacement.iter().for_each(&mut push),
        }
    }
    for (n, d) in draws {
        w.def.nodes[n].draws[d].lod_controlled = true;
    }
}

/// Renderers no LOD component claims: Unity draws them only when enabled; a `*LOD<n>` name
/// under no component is taken as a lower level that something would switch.
fn skip_unclaimed(w: &mut Walker<'_>) {
    for (index, node) in w.def.nodes.iter_mut().enumerate() {
        let enabled = w.infos.get(&index).is_none_or(|i| i.enabled);
        let suffix = w.lod_suffix.get(index).copied().unwrap_or(false);
        for d in node.draws.iter_mut().filter(|d| !d.lod_controlled) {
            if !enabled {
                d.skipped = Some("renderer disabled");
            } else if suffix {
                d.skipped = Some("LOD>0 name, no LOD component");
            }
        }
    }
}

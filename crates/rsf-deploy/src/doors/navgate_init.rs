//! `Door.InitializeNavGate` (see [`super::navgate`]).

use std::collections::HashSet;

use super::bounds::Bounds;
use super::colliders::try_get_root_collider_union;
use super::navgate::{CacheEntry, GateDef, LEAF_BONE_NAMES, NavGate, NavGateEnv, capture_leaf_rest_slabs, snap_leaves_closed_for_measure};

/// The roots InitializeNavGate measures: the leaf bones (first match per name, case-insensitive)
/// and the model's root bone, then the busy and closed collider roots; `.1` = the leaf count.
fn gate_roots(env: &mut dyn NavGateEnv, door: u64) -> (Vec<u64>, usize) {
    let mut found: [Option<u64>; LEAF_BONE_NAMES.len()] = [None; LEAF_BONE_NAMES.len()];
    for (t, name) in env.transforms_in_children(door) {
        if let Some(i) = (0..LEAF_BONE_NAMES.len()).find(|&i| found[i].is_none() && name.eq_ignore_ascii_case(LEAF_BONE_NAMES[i])) {
            found[i] = Some(t);
        }
    }
    let mut roots: Vec<u64> = found.into_iter().flatten().collect();
    if let Some(rb) = env.model_root_bone(door)
        && !roots.contains(&rb)
    {
        roots.push(rb);
    }
    let leaves = roots.len();
    roots.extend(env.busy_collider_roots(door));
    roots.extend(env.closed_collider_roots(door));
    (roots, leaves)
}

/// The moving colliders' union over `roots` (claimed into `g.moving_colliders`); the leaf roots
/// that had one become swing roots.
fn aperture_union(env: &mut dyn NavGateEnv, door: u64, roots: &[u64], leaves: usize, g: &mut NavGate) -> Option<Bounds> {
    let mut aperture: Option<Bounds> = None;
    for (k, &root) in roots.iter().enumerate() {
        let claimed = g.moving_colliders.get_or_insert_with(HashSet::new);
        let Some(cols) = env.colliders(root) else { continue };
        let w2l = env.world_to_local(door);
        let Some(u) = try_get_root_collider_union(&cols, Some(claimed), &w2l) else { continue };
        match aperture.as_mut() {
            Some(a) => a.encapsulate(&u),
            None => aperture = Some(u),
        }
        if k < leaves {
            let sr = g.swing_roots.get_or_insert_with(Vec::new);
            if !sr.contains(&root) {
                sr.push(root);
            }
        }
    }
    aperture
}

fn v3(v: [f32; 3]) -> String {
    format!("({:.2}, {:.2}, {:.2})", v[0], v[1], v[2])
}

/// port: Door.InitializeNavGate — the moving colliders' union (leaves posed closed) is the raw
/// aperture; under 1 m tall or topping out below 1.5 m it isn't a gate. A cached prefab reuses
/// its leaf slabs; else the swing roots' open poses are measured (an unmeasurable pose: no leaf).
pub fn initialize_nav_gate(env: &mut dyn NavGateEnv, door: u64, def: &GateDef, flags: i32, g: &mut NavGate) {
    g.is_gate = false;
    g.moving_colliders = None;
    g.swing_roots = None;
    g.leaf_rest_slabs = None;
    if env.use_unity_navmesh() || !env.gates_enabled() || !def.allow_nav_gate {
        return;
    }
    let cached = env.cache_get(def.prefab_id);
    if cached.as_ref().is_some_and(|c| !c.is_gate) {
        return;
    }
    let (roots, leaves) = gate_roots(env, door);
    snap_leaves_closed_for_measure(env, door, def, flags);
    let union = aperture_union(env, door, &roots, leaves, g);
    let Some(aperture) = union.filter(|b| b.size()[1] >= 1.0 && b.max()[1] >= 1.5) else {
        not_gated(env, def, cached.is_some(), g, union.as_ref());
        return;
    };
    g.aperture_raw_local = aperture;
    env.refresh_nav_aperture(g);
    let mut unmeasured = false;
    if let Some(c) = &cached {
        g.leaf_rest_slabs = c.leaf_rest_slabs.clone();
        g.leaf_reverse_slab_start = c.leaf_reverse_slab_start;
        g.leaf_region_local = c.leaf_region_local;
        if g.leaf_rest_slabs.is_none() {
            g.swing_roots = None;
        }
    } else if g.swing_roots.is_some() {
        capture_leaf_rest_slabs(env, door, def, flags, g);
        unmeasured = g.leaf_rest_slabs.is_none();
        match g.leaf_rest_slabs.as_deref() {
            Some([first, rest @ ..]) => {
                let mut region = *first;
                for s in rest {
                    region.encapsulate(s);
                }
                g.leaf_region_local = region;
            }
            _ => {
                if env.verbose_logs() {
                    env.log(&format!("RustNav door gate: {} has no measurable open pose, leaf blocking off", def.short_name));
                }
                g.swing_roots = None;
                g.leaf_rest_slabs = None;
            }
        }
    }
    g.is_gate = true;
    if cached.is_none() && !unmeasured {
        let e = CacheEntry {
            is_gate: true,
            leaf_rest_slabs: g.leaf_rest_slabs.clone(),
            leaf_reverse_slab_start: g.leaf_reverse_slab_start,
            leaf_region_local: g.leaf_region_local,
        };
        env.cache_set(def.prefab_id, e);
    }
}

/// InitializeNavGate's not-a-gate exit; `b` = the union when there was one.
fn not_gated(env: &mut dyn NavGateEnv, def: &GateDef, cached: bool, g: &mut NavGate, b: Option<&Bounds>) {
    if env.verbose_logs() {
        let text = match b {
            Some(b) => format!("aperture flat or too low to gate (size {}, top {:.2})", v3(b.size()), b.max()[1]),
            None => "no moving colliders classified".to_owned(),
        };
        env.log(&format!("RustNav door gate: {} not gated, {text}", def.short_name));
    }
    g.moving_colliders = None;
    g.swing_roots = None;
    g.leaf_rest_slabs = None;
    if !cached {
        env.cache_set(def.prefab_id, CacheEntry { is_gate: false, ..CacheEntry::default() });
    }
}

//! The tree bonus game's X marker: a `TreeMarker` entity placed from the prefab's
//! `TreeMarkerData`, hit-tested and removed by `tree`.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;
use crate::math::unity::builtins::euler3 as euler;
use serde_json::Value;

use super::pins::SpawnPins;
use super::tree::TreeState;
use crate::combat::hit::HitInfo;
use crate::entity::bounds::scale_of;
use crate::entity::{NetIndex, Networkable, Transform, kill, spawn};
use crate::math::Vec3;
use crate::math::rot::{euler_angles, look_rotation_normal};
use crate::rand;

const NEARBY_POINT: &str = "TreeMarkerData.GetNearbyPoint";
use crate::truth::Prefabs;

const MARKER_PREFAB: &str =
    "assets/content/nature/treesprefabs/trees/effects/tree_marking_nospherecast.prefab";

pub fn marker_entity(world: &World, s: &TreeState) -> Option<Entity> {
    s.marker
        .and_then(|id| world.resource::<NetIndex>().0.get(&id).copied())
}

/// The marker's position and `transform.up`.
pub fn marker_pose(world: &World, m: Entity) -> (PVec3, PVec3) {
    let tf = world.get::<Transform>(m).copied().unwrap_or_default();
    let q = euler(tf.rotation.x, tf.rotation.y, tf.rotation.z);
    (tf.position.into(), q.rotate(PVec3::UP))
}

/// port: TreeEntity.DidHitMarker (TreeMarkerData prefabs: the hit inside a 0.2 m cube on the marker).
#[crate::probe::hit]
pub fn did_hit_marker(world: &World, m: Entity, info: &HitInfo) -> bool {
    let (p, _) = marker_pose(world, m);
    let d = info.hit_position_world - p;
    d.x.abs() <= 0.1 && d.y.abs() <= 0.1 && d.z.abs() <= 0.1
}

/// port: TreeEntity.CleanupMarker
#[crate::probe::hit]
pub fn cleanup_marker(world: &mut World, s: &mut TreeState) {
    if let Some(m) = marker_entity(world, s) {
        kill::kill(world, m);
    }
    s.marker = None;
}

fn v(j: &Value, k: &str) -> Option<PVec3> {
    let o = j.get(k)?;
    let c = |n: &str| o.get(n).and_then(Value::as_f64).map(|x| x as f32);
    Some(rsf_physics::v3(c("x")?, c("y")?, c("z")?))
}

/// port: TreeEntity.SpawnNewHotspotMarker → TreeMarkerData.GetNearbyPoint (`ProcessAngleChecks`
/// off: the marker nearest `from`, distances jittered ×[0.95, 1.05]; a `gather::pins` spot
/// replaces the random choice). Trees without marker data (the collider-projection path) get
/// none [TODO: serverCollider.ClosestPoint].
#[crate::probe::hit]
pub fn spawn_marker(world: &mut World, e: Entity, from: PVec3) {
    let Some(data) = world
        .get::<Networkable>(e)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .and_then(|p| p.components.tree_markers.clone())
    else {
        return;
    };
    let markers: Vec<(PVec3, PVec3)> = data
        .get("Markers")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|m| Some((v(m, "LocalPosition")?, v(m, "LocalNormal")?)))
                .collect()
        })
        .unwrap_or_default();
    if markers.is_empty() {
        return;
    }
    let min_y = data
        .get("MinY")
        .and_then(Value::as_f64)
        .map_or(0.2, |x| x as f32);
    let Some(mut s) = world.get::<TreeState>(e).cloned() else {
        return;
    };
    let tf = world.get::<Transform>(e).copied().unwrap_or_default();
    let rot = euler(tf.rotation.x, tf.rotation.y, tf.rotation.z);
    let scale = scale_of(world, e);
    let pos: PVec3 = tf.position.into();
    let local = |w: PVec3| {
        let l = rot.conjugate().rotate(w - pos);
        rsf_physics::v3(l.x / scale.x, l.y / scale.y, l.z / scale.z)
    };
    let node = world.get::<Networkable>(e).map_or(0, |n| n.id.0);
    if let Some(pin) = world.resource_mut::<SpawnPins>().take(node) {
        let (at, rotation) = pin.pose();
        let lp = local(at.into());
        s.last_hit_marker_index = (0..markers.len())
            .min_by(|&a, &b| crate::math::unity::sqr_magnitude(markers[a].0 - lp).total_cmp(&crate::math::unity::sqr_magnitude(markers[b].0 - lp)))
            .map_or(-1, |i| i as i32);
        return place_marker(world, e, s, at, rotation);
    }
    let local_from = local(from);
    let n = markers.len() as i32;
    let mut i = rand::range_int(world, NEARBY_POINT, 0, n);
    let (mut best, mut best_i) = (f32::MAX, -1);
    // Vanilla's loop neither advances past the ignored index nor past a too-low marker.
    for _ in 0..n {
        if s.last_hit_marker_index == i {
            continue;
        }
        let (lp, _) = markers[i as usize];
        if lp.y >= min_y {
            let mut p = lp;
            p.y = crate::math::mathf::lerp(p.y, local_from.y, 0.5);
            let jitter = rand::range(world, NEARBY_POINT, 0.95, 1.05);
            let d = crate::math::unity::sqr_magnitude(p - local_from) * jitter;
            if d < best {
                best = d;
                best_i = i;
            }
            i = (i + 1) % n;
        }
    }
    let k = if best_i > -1 { best_i as usize } else { 0 };
    if best_i > -1 {
        s.last_hit_marker_index = best_i;
    }
    let (lp, ln) = markers[k];
    let world_pos = pos + rot.rotate(lp.mul_elem(scale));
    let rotation = euler_angles(look_rotation_normal(rot.rotate(ln)));
    place_marker(world, e, s, world_pos.into(), rotation.into());
}

fn place_marker(world: &mut World, e: Entity, mut s: TreeState, at: Vec3, rotation: Vec3) {
    let prefab = world.resource::<Prefabs>().id_of(MARKER_PREFAB);
    let one = Vec3::new(1.0, 1.0, 1.0);
    s.marker = prefab
        .and_then(|p| spawn::spawn_prefab(world, p, at, rotation, one))
        .and_then(|m| world.get::<Networkable>(m).map(|n| n.id));
    world.entity_mut(e).insert(s);
}

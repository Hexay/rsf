//! `GroundWatch` + `DestroyOnGroundMissing`: a deployable (or debris) re-checks its ground when a
//! neighbour's physics changes (`StabilityEntity.UpdateSurroundingsQueue.NotifyNeighbours`) and
//! dies when it is gone. Data: placement.json `groundWatch` / `destroyOnGroundMissing` per
//! construction, and the top-level `ground` list for other prefabs (tools/placebake).

use std::collections::HashMap;
use std::sync::Arc;

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3, Volume};
use serde_json::Value as Json;

use super::defs::{Bounds, Construction};
use super::geom::{mul, obb, obb_volume, rot};
use super::json::{bool_of, f32_of, mask, pose, prefab_ids, vec3_of};
use super::socket_def::ModKind;
use super::vis::{colliders, entity_of};
use super::{Block, BuildingDefs, Decay};
use crate::combat::hurt::Combat;
use crate::entity::invoke::{Invoke, schedule};
use crate::entity::{Networkable, Transform};
use crate::physics::Physics;

/// `ConVar.Physics.groundwatchfails` / `groundwatchdelay` defaults.
const GROUNDWATCH_FAILS: u32 = 1;
const GROUNDWATCH_DELAY: f32 = 0.1;
/// `HasBuildingBlock`'s `Vis.Colliders` mask off a boat (`Layers.Construction`).
const CONSTRUCTION: i32 = 2_097_152;

/// One `GroundWatch` component, its ground point in root space.
#[derive(Debug, Clone, PartialEq)]
pub struct GroundWatchDef {
    pub point: Vec3,
    pub layers: i32,
    pub radius: f32,
    pub need_building_block: bool,
    pub need_only_one_area_check: bool,
    pub whitelist: Vec<u32>,
}

/// A prefab's watches and whether it has `DestroyOnGroundMissing`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GroundWatchSet {
    pub watches: Vec<GroundWatchDef>,
    pub destroy: bool,
}

/// Failed checks in a row, per watch of the entity; then the watches whose GameObject is inactive
/// (no `OnPhysicsNeighbourChanged` broadcast reaches them: a cut tin-can wire tip).
#[derive(Component, Debug, Clone, Default)]
pub struct GroundWatchFails(pub Vec<u32>, pub Vec<bool>);

/// `SetActive` on watch `i`'s GameObject.
pub fn set_watch_active(world: &mut World, e: Entity, i: usize, active: bool) {
    let mut fails = world.get::<GroundWatchFails>(e).cloned().unwrap_or_default();
    if fails.1.len() <= i {
        fails.1.resize(i + 1, false);
    }
    fails.1[i] = !active;
    world.entity_mut(e).insert(fails);
}

/// A baked `groundWatch` list: `transform.TransformPoint(groundPosition)` of each component's
/// node, in root space.
pub fn parse(list: &Json) -> Vec<GroundWatchDef> {
    let mut out = Vec::new();
    for g in list.as_array().into_iter().flatten() {
        let f = g.get("fields").unwrap_or(&Json::Null);
        let (pos, r) = pose(g);
        let s = g["scale"].as_array().map_or([1.0; 3], |a| {
            [0, 1, 2].map(|i| a.get(i).and_then(Json::as_f64).unwrap_or(1.0) as f32)
        });
        let local = vec3_of(f, "groundPosition");
        let scaled = rsf_physics::v3(local.x * s[0], local.y * s[1], local.z * s[2]);
        out.push(GroundWatchDef {
            point: pos + rot(r, scaled),
            layers: mask(f, "layers"),
            radius: f32_of(f, "radius"),
            need_building_block: bool_of(f, "needBuildingBlock"),
            need_only_one_area_check: bool_of(f, "needOnlyOneAreaCheckValid"),
            whitelist: prefab_ids(f, "whitelist"),
        });
    }
    out
}

/// Every watched prefab of placement.json: constructions by `prefabID`, the `ground` list by path.
pub fn load(bake: &Json, prefabs: &crate::truth::Prefabs) -> HashMap<u32, Arc<GroundWatchSet>> {
    let mut out = HashMap::new();
    let mut add = |id: Option<u32>, j: &Json| {
        let watches = parse(&j["groundWatch"]);
        if let (Some(id), false) = (id, watches.is_empty()) {
            let destroy = bool_of(j, "destroyOnGroundMissing");
            out.insert(id, Arc::new(GroundWatchSet { watches, destroy }));
        }
    };
    for p in bake["prefabs"].as_array().into_iter().flatten() {
        add(p["prefabID"].as_u64().map(|v| v as u32), p);
    }
    for p in bake["ground"].as_array().into_iter().flatten() {
        add(p["path"].as_str().and_then(|s| prefabs.id_of(s)), p);
    }
    out
}

fn pose_of(world: &World, e: Entity) -> Option<(Vec3, Quat)> {
    let t = world.get::<Transform>(e)?;
    Some((t.position.into(), crate::entity::bounds::rotation_of(world, e)))
}

fn alive(world: &World, e: Entity) -> bool {
    world.get::<Combat>(e).is_none_or(|c| !c.dead)
}

fn has_parent(world: &World, e: Entity) -> bool {
    world.get::<crate::weapons::world_object::Parented>(e).is_some()
        || crate::base::slots::parent_of(world, e).is_some()
}

/// port: SocketMod_AreaCheck.DoCheck(Vector3, Quaternion, BaseEntity) — the entity's own
/// colliders do not count.
#[crate::probe::hit]
fn area_check(world: &World, phys: &Physics, e: Entity, at: (Vec3, Quat), m: &super::socket_def::SocketModDef) -> bool {
    let ModKind::AreaCheck { center, extents, layer_mask, wants_inside, .. } = m.kind else {
        return true;
    };
    let me = world.get::<Networkable>(e).map(|n| n.id.0);
    let b = obb(at.0 + rot(at.1, m.position), mul(at.1, m.rotation), Bounds { center, extents });
    let found = colliders(phys, &obb_volume(&b), layer_mask)
        .iter()
        .any(|h| h.owner == 0 || Some(h.owner) != me);
    found == wants_inside
}

/// port: GroundWatch.LegacyRadiusCheck — world geometry counts, as does an entity of the same
/// building (or either outside one), whitelisted when there is a whitelist.
#[crate::probe::hit]
fn legacy_radius_check(world: &World, phys: &Physics, e: Entity, g: &GroundWatchDef, at: (Vec3, Quat)) -> bool {
    let point = at.0 + rot(at.1, g.point);
    let building = |x: Entity| world.get::<Decay>(x).map_or(0, |d| d.building_id);
    for h in colliders(phys, &Volume::Sphere { center: point, radius: g.radius }, g.layers) {
        if h.owner == 0 {
            return true;
        }
        let Some(other) = entity_of(world, h.owner) else { continue };
        if other == e || !alive(world, other) {
            continue;
        }
        let prefab = world.get::<Networkable>(other).map_or(0, |n| n.prefab_id);
        if !g.whitelist.is_empty() && !g.whitelist.contains(&prefab) {
            continue;
        }
        let (mine, theirs) = (building(e), building(other));
        if mine == 0 || theirs == 0 || mine == theirs {
            return true;
        }
    }
    false
}

/// port: GroundWatch.HasBuildingBlock (not on a boat).
#[crate::probe::hit]
fn has_building_block(world: &World, phys: &Physics, g: &GroundWatchDef, at: (Vec3, Quat)) -> bool {
    let point = at.0 + rot(at.1, g.point);
    colliders(phys, &Volume::Sphere { center: point, radius: g.radius }, CONSTRUCTION)
        .iter()
        .filter_map(|h| entity_of(world, h.owner))
        .any(|b| world.get::<Block>(b).is_some() && alive(world, b))
}

/// port: GroundWatch.OnGround — a parented entity is grounded; every `wantsInside` area check of
/// its `Construction`'s sockets must pass (or one, with `needOnlyOneAreaCheckValid`); then the
/// radius check.
#[crate::probe::hit]
fn on_ground(world: &World, e: Entity, c: Option<&Construction>, g: &GroundWatchDef) -> bool {
    if has_parent(world, e) {
        return true;
    }
    let (Some(phys), Some(at)) = (world.get_resource::<Physics>(), pose_of(world, e)) else {
        return true;
    };
    for m in c.into_iter().flat_map(|c| c.sockets.iter()).flat_map(|s| &s.mods) {
        if !matches!(m.kind, ModKind::AreaCheck { wants_inside: true, .. }) {
            continue;
        }
        let pass = area_check(world, phys, e, at, m);
        if g.need_only_one_area_check && pass {
            return true;
        }
        if !g.need_only_one_area_check && !pass {
            return false;
        }
    }
    legacy_radius_check(world, phys, e, g, at)
}

fn grounded(world: &World, e: Entity, c: Option<&Construction>, g: &GroundWatchDef) -> bool {
    on_ground(world, e, c, g)
        && (!g.need_building_block
            || world.get_resource::<Physics>().zip(pose_of(world, e)).is_some_and(|(phys, at)| has_building_block(world, phys, g, at)))
}

/// port: GroundWatch.OnPhysicsNeighbourChanged for each of the entity's watches.
#[crate::probe::hit]
pub fn on_physics_neighbour_changed(world: &mut World, e: Entity) {
    let Some(prefab) = world.get::<Networkable>(e).map(|n| n.prefab_id) else {
        return;
    };
    let Some(defs) = world.get_resource::<BuildingDefs>() else {
        return;
    };
    let (Some(set), c) = (defs.ground.get(&prefab).cloned(), defs.get(prefab)) else {
        return;
    };
    if !alive(world, e) {
        return;
    }
    let mut fails = world.get::<GroundWatchFails>(e).cloned().unwrap_or_default();
    fails.0.resize(set.watches.len(), 0);
    let mut retry = false;
    for (i, g) in set.watches.iter().enumerate() {
        if fails.1.get(i) == Some(&true) {
            continue;
        }
        if grounded(world, e, c.as_deref(), g) {
            fails.0[i] = 0;
            continue;
        }
        fails.0[i] += 1;
        tracing::debug!(target: "rsf_server::building", "GroundWatch failed: prefab {prefab} at {:?}", pose_of(world, e).map(|p| p.0));
        if fails.0[i] >= GROUNDWATCH_FAILS {
            world.entity_mut(e).insert(fails);
            if crate::deployable::electric::tin_can::is_tin_can(world, e) {
                // watch 0 is the can's `groundWatch`, 1 its `wireGroundWatch` (placement order)
                let ok = |w: &World, k: usize| set.watches.get(k).is_none_or(|g| grounded(w, e, c.as_deref(), g));
                let (main, wire) = (ok(world, 0), ok(world, 1));
                return crate::deployable::electric::tin_can::on_ground_missing(world, e, main, wire);
            }
            return on_ground_missing(world, e, set.destroy);
        }
        retry = true;
    }
    // A first insert moves the entity's archetype and reorders queries; skip it while all-zero.
    if retry || world.get::<GroundWatchFails>(e).is_some() {
        world.entity_mut(e).insert(fails);
    }
    if retry {
        schedule(world, e, Invoke::GroundWatch, GROUNDWATCH_DELAY);
    }
}

/// port: DestroyOnGroundMissing.OnGroundMissing — `Die()` for a combat entity, else `Kill(Gib)`.
#[crate::probe::hit]
fn on_ground_missing(world: &mut World, e: Entity, destroy: bool) {
    if !destroy || crate::plugins::world_hooks::single(world, rsf_plugins::Hook::OnEntityGroundMissing, e) {
        return;
    }
    if world.get::<Combat>(e).is_none() {
        return crate::entity::kill::kill_mode(world, e, rsf_net::DestroyMode::GIB);
    }
    if crate::combat::hurt::die(world, e) {
        crate::melee::on_died(world, e, &crate::combat::hit::HitInfo::default());
    }
}

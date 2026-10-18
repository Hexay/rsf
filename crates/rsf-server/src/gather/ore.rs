//! `OreResourceEntity` / `StagedResourceEntity`: the hotspot minigame (an `OreHotSpot` entity on
//! the node's mesh; hitting it chains `gatherScale` up to ×3) and the networked damage stage.

use bevy_ecs::prelude::*;
use rsf_physics::math::unity::{euler, normalized_managed as normalized};
use rsf_physics::{QueryFilter, Vec3 as PVec3};

use super::invoke::{Invoke, schedule};
use super::resource::base_on_attacked;
use crate::combat::effects::run_at;
use crate::combat::hit::HitInfo;
use crate::entity::bounds::position;
use crate::entity::colliders::owner;
use crate::entity::rpc::{rpc_to_group, vector_arg};
use crate::entity::tick_history::magnitude;
use crate::entity::{NetId, NetIndex, Networkable, Transform, kill, spawn};
use crate::math::Vec3;
use crate::math::rot::{euler_angles, look_rotation};
use crate::physics::Physics;
use crate::sim::SimRng;
use crate::truth::fields::ResourceFields;
use crate::truth::{PrefabInfo, Prefabs, StringPool};

#[derive(Component, Debug, Clone, Default)]
pub struct OreState {
    pub bonuses_killed: i32,
    pub bonuses_spawned: i32,
    pub hotspot: Option<NetId>,
    /// `lastNodeDir`, node-local.
    pub last_node_dir: PVec3,
    /// `spawnBonusHitRay`: (origin, direction).
    pub spawn_bonus_hit_ray: Option<(PVec3, PVec3)>,
    pub stage: i32,
}

pub(super) fn prefab(world: &World, e: Entity) -> Option<PrefabInfo> {
    let id = world.get::<Networkable>(e)?.prefab_id;
    world.resource::<Prefabs>().get(id).cloned()
}

pub(super) fn fields(world: &World, e: Entity) -> ResourceFields {
    prefab(world, e)
        .and_then(|p| p.fields.resource)
        .unwrap_or_default()
}

pub(super) fn hotspot_entity(world: &World, s: &OreState) -> Option<Entity> {
    s.hotspot
        .and_then(|id| world.resource::<NetIndex>().0.get(&id).copied())
}

/// port: OreResourceEntity.OnAttacked — no hotspot-bypass tools (jackhammer) among M2's weapons.
pub fn on_attacked(world: &mut World, e: Entity, info: &mut HitInfo) {
    if !info.did_gather && info.gather_scale > 0.0 {
        let f = fields(world, e);
        if f.use_hotspot_minigame {
            minigame(world, e, info, &f);
        } else {
            info.gather_scale = 1.0;
        }
    }
    base_on_attacked(world, e, info);
}

fn minigame(world: &mut World, e: Entity, info: &mut HitInfo, f: &ResourceFields) {
    let Some(mut s) = world.get::<OreState>(e).cloned() else {
        return;
    };
    let first = hotspot_entity(world, &s).is_none();
    if first {
        let ray = (info.point_start, info.attack_normal());
        s.hotspot = spawn_bonus_spot_on_ray(world, e, &mut s, ray, f);
    }
    let spot = hotspot_entity(world, &s);
    let dist = spot.map_or(f32::MAX, |h| {
        magnitude(info.hit_position_world - position(world, h).unwrap_or_default())
    });
    let radius = f
        .bonus_prefab
        .as_deref()
        .and_then(|p| world.resource::<Prefabs>().id_of(p))
        .and_then(|id| world.resource::<Prefabs>().get(id))
        .and_then(|p| p.components.hotspot_radius)
        .unwrap_or(0.15);
    if first || dist <= radius * 1.5 {
        s.bonuses_killed += 1;
        info.gather_scale = 1.0 + (s.bonuses_killed as f32 * 0.5).clamp(0.0, 2.0);
        if let Some(h) = spot {
            fire_finish_effect(world, h);
            let mut args = s.bonuses_killed.to_le_bytes().to_vec();
            args.extend(vector_arg(position(world, h).unwrap_or_default().into()));
            let name = world.resource::<StringPool>().get("PlayBonusLevelSound");
            rpc_to_group(world, e, name, args);
        }
    } else if s.bonuses_killed > 0 {
        s.bonuses_killed = 0;
        let (p, up) = pose(world, e);
        if let Some(fx) = &f.bonus_fail_effect {
            run_at(world, fx, p, up, 0);
        }
    }
    if s.bonuses_killed > 0 {
        cleanup(world, &mut s);
    }
    if hotspot_entity(world, &s).is_none() {
        if first {
            s.spawn_bonus_hit_ray = Some((info.point_start, info.attack_normal()));
            let (p, _) = pose(world, e);
            let mut d = normalized(info.point_start - (p + rsf_physics::v3(0.0, 0.5, 0.0)));
            if d.y > 0.5 {
                let excess = d.y - 0.5;
                d = rsf_physics::v3(d.x + excess, excess, d.z + excess);
            }
            s.last_node_dir = rotation(world, e).conjugate().rotate(d);
        }
        schedule(world, e, Invoke::RespawnBonus, 0.25);
    }
    world.entity_mut(e).insert(s);
}

fn rotation(world: &World, e: Entity) -> rsf_physics::Quat {
    let r = world
        .get::<Transform>(e)
        .map(|t| t.rotation)
        .unwrap_or_default();
    euler(r.x, r.y, r.z)
}

fn pose(world: &World, e: Entity) -> (PVec3, PVec3) {
    let q = rotation(world, e);
    (position(world, e).unwrap_or_default(), q.rotate(PVec3::UP))
}

/// port: OreHotSpot.FireFinishEffect — `finishEffect` at the spot, facing its forward.
fn fire_finish_effect(world: &mut World, h: Entity) {
    let Some(fx) = prefab(world, h).and_then(|p| p.fields.finish_effect) else {
        return;
    };
    let (p, _) = pose(world, h);
    let fwd = rotation(world, h).rotate(rsf_physics::v3(0.0, 0.0, 1.0));
    run_at(world, &fx, p, fwd, 0);
}

/// port: OreResourceEntity.CleanupBonus
fn cleanup(world: &mut World, s: &mut OreState) {
    if let Some(h) = hotspot_entity(world, s) {
        kill::kill(world, h);
    }
    s.hotspot = None;
}

/// `CleanupBonus` from outside (death).
pub fn cleanup_bonus(world: &mut World, e: Entity) {
    if let Some(mut s) = world.get::<OreState>(e).cloned() {
        cleanup(world, &mut s);
        world.entity_mut(e).insert(s);
    }
}

/// port: OreResourceEntity.RespawnBonus (the invoke)
pub fn respawn_bonus(world: &mut World, e: Entity) {
    let Some(mut s) = world.get::<OreState>(e).cloned() else {
        return;
    };
    let f = fields(world, e);
    cleanup(world, &mut s);
    s.hotspot = match s.spawn_bonus_hit_ray.take() {
        Some(ray) => spawn_bonus_spot_on_ray(world, e, &mut s, ray, &f),
        None => spawn_bonus_spot(world, e, &mut s, &f),
    };
    world.entity_mut(e).insert(s);
}

/// The node's own colliders hit by a ray (`ResourceMeshColliders[0].Raycast`, 15 m).
fn node_raycast(world: &World, e: Entity, origin: PVec3, dir: PVec3) -> Option<(PVec3, PVec3)> {
    let id = owner(world.get::<Networkable>(e)?.id);
    let phys = world.resource::<Physics>();
    let mut hits = Vec::new();
    phys.world
        .raycast_all(origin, dir, 15.0, &QueryFilter::mask(-1), &mut hits);
    hits.into_iter()
        .filter(|h| h.owner == id)
        .min_by(|a, b| a.distance.total_cmp(&b.distance))
        .map(|h| (h.point, h.normal))
}

/// `OreHotSpot.owner` (`OreOwner`).
#[derive(Component, Debug, Clone, Copy)]
pub struct HotspotOwner(pub Entity);

fn spawn_hotspot(
    world: &mut World,
    e: Entity,
    at: PVec3,
    normal: PVec3,
    f: &ResourceFields,
) -> Option<NetId> {
    let id = world
        .resource::<Prefabs>()
        .id_of(f.bonus_prefab.as_deref()?)?;
    let rot = euler_angles(look_rotation(normal, PVec3::UP));
    let h = spawn::spawn_prefab(world, id, at.into(), rot.into(), Vec3::new(1.0, 1.0, 1.0))?;
    world.entity_mut(h).insert(HotspotOwner(e));
    world.get::<Networkable>(h).map(|n| n.id)
}

/// port: OreHotSpot.OnDied — the finish effect.
pub fn hotspot_died(world: &mut World, h: Entity) {
    fire_finish_effect(world, h);
}

/// port: OreResourceEntity.SpawnBonusSpotOnRay — on the mesh where the ray meets it, else
/// `SpawnBonusSpot(lastNodeDir)`.
fn spawn_bonus_spot_on_ray(
    world: &mut World,
    e: Entity,
    s: &mut OreState,
    (origin, dir): (PVec3, PVec3),
    f: &ResourceFields,
) -> Option<NetId> {
    f.bonus_prefab.as_ref()?;
    let dir = normalized(dir);
    match node_raycast(world, e, origin, dir) {
        Some((p, n)) => spawn_hotspot(world, e, p - dir * 0.025, n, f),
        None => spawn_bonus_spot(world, e, s, f),
    }
}

/// port: OreResourceEntity.SpawnBonusSpot — the next spot turned sideways from the last
/// direction around the node (stage-dependent), cast onto the mesh toward its centre. The mesh
/// bounds centre is the prefab bounds' centre [inferred].
fn spawn_bonus_spot(
    world: &mut World,
    e: Entity,
    s: &mut OreState,
    f: &ResourceFields,
) -> Option<NetId> {
    f.bonus_prefab.as_ref()?;
    let (pos, up) = pose(world, e);
    let rot = rotation(world, e);
    let center = prefab(world, e)
        .and_then(|p| p.bounds)
        .map_or(PVec3::ZERO, |b| b.center);
    let world_center = pos + rot.rotate(center);
    let start = if s.last_node_dir == PVec3::ZERO {
        let h = if f.height_offset != 0.0 {
            f.height_offset
        } else {
            0.5
        };
        let a = world
            .resource_mut::<SimRng>()
            .range(0.0, std::f32::consts::TAU);
        let dir = rot.rotate(rsf_physics::v3(a.cos(), 0.0, a.sin()));
        s.last_node_dir = dir;
        pos + up * (center.y + h) + normalized(dir) * 5.0
    } else {
        let side = s.last_node_dir.cross(PVec3::UP);
        let (amount, sign, lift) = {
            let mut rng = world.resource_mut::<SimRng>();
            let amount = rng.range(0.25, 0.5) + s.stage as f32 * 0.25;
            let sign = if rng.range_int(0, 2) == 0 { -1.0 } else { 1.0 };
            (amount, sign, rng.range(1.0, 1.5))
        };
        s.last_node_dir = normalized(s.last_node_dir + side * (amount * sign));
        pos + rot.rotate(s.last_node_dir) * 2.0 + up * (center.y + lift)
    };
    s.bonuses_spawned += 1;
    let dir = normalized(world_center - start);
    let (p, n) = node_raycast(world, e, start, dir)?;
    spawn_hotspot(world, e, p - dir * 0.025, n, f)
}

/// port: OreResourceEntity.FinishBonusAssigned (the dispenser's SendMessage)
pub fn finish_bonus_assigned(world: &mut World, e: Entity) {
    let f = fields(world, e);
    if let (true, Some(fx)) = (world.get::<OreState>(e).is_some(), f.finish_effect) {
        let (p, up) = pose(world, e);
        run_at(world, &fx, p, up, 0);
    }
}

//! `OreResourceEntity` / `StagedResourceEntity`: the hotspot minigame (an `OreHotSpot` entity on
//! the node's mesh; hitting it chains `gatherScale` up to ×3) and the networked damage stage.
//! Where hotspots go: `ore_spot`.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;
use crate::math::unity::builtins::euler3 as euler;
use rsf_physics::math::unity::normalized_managed as normalized;

pub use super::ore_spot::HotspotOwner;
use crate::entity::invoke::Invoke;
use super::ore_spot::{spawn_bonus_spot, spawn_bonus_spot_on_ray};
use super::resource::base_on_attacked;
use crate::combat::effects::run_at;
use crate::combat::hit::HitInfo;
use crate::entity::bounds::position;
use crate::entity::rpc::{rpc_to_group, vector_arg};
use crate::entity::tick_history::magnitude;
use crate::entity::{NetId, NetIndex, Networkable, Transform, kill};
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

/// port: OreResourceEntity.OnAttacked — a hotspot-bypass tool (`ResourceGatherItemConfig`)
/// chains every hit, capped by its scale.
#[crate::probe::hit]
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
    let bypass = super::bypass::hotspot_bypass(world, e, info);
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
    if first || bypass.is_some() || dist <= radius * 1.5 {
        s.bonuses_killed += 1;
        let cap = 2.0 * bypass.unwrap_or(1.0);
        info.gather_scale = 1.0 + crate::math::mathf::clamp(s.bonuses_killed as f32 * 0.5, 0.0, cap);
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
        crate::entity::invoke_lockstep::invoke(world, e, Invoke::RespawnBonus, 0.25);
    }
    world.entity_mut(e).insert(s);
}

pub(super) fn rotation(world: &World, e: Entity) -> rsf_physics::Quat {
    let r = world
        .get::<Transform>(e)
        .map(|t| t.rotation)
        .unwrap_or_default();
    euler(r.x, r.y, r.z)
}

pub(super) fn pose(world: &World, e: Entity) -> (PVec3, PVec3) {
    let q = rotation(world, e);
    (position(world, e).unwrap_or_default(), q.rotate(PVec3::UP))
}

/// port: OreHotSpot.FireFinishEffect — `finishEffect` at the spot, facing its forward.
#[crate::probe::hit]
fn fire_finish_effect(world: &mut World, h: Entity) {
    let Some(fx) = prefab(world, h).and_then(|p| p.fields.finish_effect) else {
        return;
    };
    let (p, _) = pose(world, h);
    let fwd = rotation(world, h).rotate(rsf_physics::v3(0.0, 0.0, 1.0));
    run_at(world, &fx, p, fwd, 0);
}

/// port: OreResourceEntity.CleanupBonus
#[crate::probe::hit]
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
#[crate::probe::hit]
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

/// port: OreHotSpot.OnDied — the finish effect.
#[crate::probe::hit]
pub fn hotspot_died(world: &mut World, h: Entity) {
    fire_finish_effect(world, h);
}

/// port: OreResourceEntity.FinishBonusAssigned (the dispenser's SendMessage)
#[crate::probe::hit]
pub fn finish_bonus_assigned(world: &mut World, e: Entity) {
    let f = fields(world, e);
    if let (true, Some(fx)) = (world.get::<OreState>(e).is_some(), f.finish_effect) {
        let (p, up) = pose(world, e);
        run_at(world, &fx, p, up, 0);
    }
}

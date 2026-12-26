//! `DecayEntity` decay: `DecayTick` → `OnDecay` — upkeep bought from the building's cupboard
//! keeps an entity protected (and slowly healing); unprotected, it takes `Decay` damage once its
//! delay has passed. The cupboard's own `DecayTick` first checks it still stands on its building.

use bevy_ecs::prelude::*;
use crate::math::cast::MonoClamp;
use rsf_physics::{Vec3, v3};

use super::cupboard::{Privilege, recalculate_group_upkeep};
use super::defs::{DecayDefs, DecayKind};
use super::lookup::{building_id, dominating, privilege_at};
use crate::building::Block;
use crate::combat::health_port::max_health;
use crate::combat::hurt::{Combat, seconds_since_attacked, set_health};
use crate::config::ServerConfig;
use crate::deployable::small::legacy_shelter;
use crate::entity::Networkable;

/// `DecayEntity`'s decay clocks.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct DecayState {
    pub decay_timer: f32,
    /// Negative: seconds of protection bought.
    pub upkeep_timer: f32,
    pub last_decay_tick: f32,
    /// `decayVariance`: vanilla rolls `Random.Range(0.95, 1)`; ours hashes the net id so the
    /// shared RNG's draws (replayed gather rolls) stay as they were.
    pub variance: f32,
}

/// `decayVariance` as vanilla drew it (lockstep only: see [`DecayState::variance`]).
#[derive(Component, Debug, Clone, Copy)]
pub struct DrawnVariance(pub f32);

#[crate::probe::hit]
/// port: DecayEntity.ServerInit's `decayVariance = Random.Range(0.95, 1)`, before the subclasses'
/// ServerInit (loot): under lockstep or a fresh boot's pinned fill, for a DecayEntity not loaded
/// from the save.
pub fn draw_variance(world: &mut World, e: Entity) {
    let decay = world.get::<Networkable>(e).and_then(|n| world.resource::<crate::truth::Prefabs>().get(n.prefab_id)).is_some_and(|i| i.is("DecayEntity"));
    let drawn = world.contains_resource::<crate::rand::shared::Shared>() || crate::rand::nested_open(world);
    if !decay || !drawn || world.get::<crate::entity::saved::Disk>(e).is_some() {
        return;
    }
    let v = crate::rand::unpinned_range(world, "DecayEntity.ServerInit", 0.95, 1.0);
    world.entity_mut(e).insert(DrawnVariance(v));
}

/// port: DecayEntity.ServerInit (the decay part) — every placed decay entity with a `Decay`
/// attribute. Called by `lifecycle::server_init`.
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    if world.get::<crate::building::Decay>(e).is_none() {
        return;
    }
    let Some(net) = world.get::<Networkable>(e) else {
        return;
    };
    let h = net.id.0.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 40;
    let hashed = 0.95 + 0.05 * (h as f32 / (1u64 << 24) as f32);
    let variance = world.get::<DrawnVariance>(e).map_or(hashed, |v| v.0);
    let now = crate::determinism::start::time(world);
    world.entity_mut(e).insert(DecayState {
        decay_timer: 0.0,
        upkeep_timer: 0.0,
        last_decay_tick: now,
        variance,
    });
}

/// port: DecayEntity.ResetUpkeepTime
#[crate::probe::hit]
pub fn reset_upkeep_time(world: &mut World, e: Entity) {
    if let Some(mut s) = world.get_mut::<DecayState>(e) {
        s.upkeep_timer = 0.0;
    }
}

fn kind(world: &World, e: Entity) -> Option<DecayKind> {
    let prefab = world.get::<Networkable>(e)?.prefab_id;
    world.get_resource::<DecayDefs>()?.get(prefab)?.decay
}

fn block_grade(world: &World, e: Entity) -> Option<i32> {
    world.get::<Block>(e).map(|b| b.grade)
}

/// port: DecayEntity.GetBuildingPrivilege — the building's dominating cupboard (a block never
/// looks further: `CanReturnEmptyBuildingPrivilege`), else the nearest by its bounds.
#[crate::probe::hit]
pub fn entity_privilege(world: &World, e: Entity) -> Option<Entity> {
    let building = building_id(world, e);
    if building != 0 {
        let d = dominating(world, building);
        if d.is_some() || world.get::<Block>(e).is_some() {
            return d;
        }
    }
    let obb = crate::entity::bounds::world_bounds(world, e)?;
    privilege_at(world, &obb, None)
}

/// `DecayTick` by type: a shelter's and its door's overrides around [`base_decay_tick`].
pub fn decay_tick(world: &mut World, e: Entity, force: bool) {
    if legacy_shelter::skips_decay(world, e) {
        return;
    }
    base_decay_tick(world, e, force);
    legacy_shelter::decay_tick(world, e);
}

/// port: DecayEntity.DecayTick
/// port: BuildingPrivlidge.DecayTick
#[crate::probe::hit]
fn base_decay_tick(world: &mut World, e: Entity, force: bool) {
    if world.get::<Privilege>(e).is_some() && !privilege_decay_tick(world, e) {
        return;
    }
    let (Some(k), Some(last)) = (kind(world, e), world.get::<DecayState>(e).map(|s| s.last_decay_tick)) else { return };
    if !force && runs_recorded(world, e) {
        return;
    }
    let cv = &world.resource::<ServerConfig>().upkeep;
    let tick = if k.tick_override() == 0.0 { cv.tick } else { k.tick_override() };
    let delta = crate::determinism::start::time(world) - last;
    if delta >= tick || force {
        on_decay(world, e, delta);
    }
}

/// `OnDecay` by type.
fn on_decay(world: &mut World, e: Entity, delta: f32) {
    if world.get::<Block>(e).is_some() {
        crate::building::wallpaper::loss::on_decay(world, e, delta);
    } else {
        base_on_decay(world, e, delta);
    }
}

/// A restored entity's `lastDecayTick` is not saved: with a recording's clocks its `OnDecay`
/// runs come from there (`recorded_on_decay`), not from the cycle.
fn runs_recorded(world: &World, e: Entity) -> bool {
    world.get::<crate::entity::saved::Restored>(e).is_some()
        && world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.clocks.recorded)
}

/// `DecayTick` → `OnDecay` on a recorded run: vanilla's Δt and, when recorded, its
/// `decayVariance` (else ours stays).
pub fn recorded_on_decay(world: &mut World, e: Entity, delta: f32, variance: Option<f32>) {
    if kind(world, e).is_none() {
        return;
    }
    if let (Some(v), Some(mut s)) = (variance, world.get_mut::<DecayState>(e)) {
        s.variance = v;
    }
    on_decay(world, e, delta);
}

/// port: BuildingPrivlidge.DecayTick's own part — group upkeep, follow the nearby block's
/// building or be destroyed without one (`Kill(Gib)`), `EnsurePrimary`. `false`: destroyed.
#[crate::probe::hit]
fn privilege_decay_tick(world: &mut World, e: Entity) -> bool {
    recalculate_group_upkeep(world, e);
    match crate::building::manager::nearby_building_block(world, e) {
        Some(b) => {
            let id = building_id(world, b);
            if id != building_id(world, e) {
                crate::building::manager::attach_to_building(world, e, id);
            }
        }
        None => {
            tracing::debug!("cupboard {e:?}: no building block nearby, destroyed");
            crate::entity::kill::kill_mode(world, e, rsf_net::DestroyMode::GIB);
            return false;
        }
    }
    // port: BuildingPrivlidge.EnsurePrimary
    let building = building_id(world, e);
    if dominating(world, building).is_some_and(|d| d != e) {
        crate::entity::kill::kill_mode(world, e, rsf_net::DestroyMode::GIB);
        return false;
    }
    true
}

/// port: Decay.ShouldDecay (BuildingBlockDecay / BuildingGradeDecay / DeployableDecay). No
/// network group is `restricted` here.
#[crate::probe::hit]
fn should_decay(world: &World, e: Entity, k: DecayKind) -> bool {
    let upkeep = world.resource::<ServerConfig>().upkeep.upkeep;
    match k {
        DecayKind::BuildingBlock { is_foundation } => {
            upkeep || is_foundation || block_grade(world, e).is_none_or(|g| g == 0)
        }
        DecayKind::BuildingGrade(_) => upkeep || super::outside::is_outside(world, e),
        DecayKind::Deployable { decay_indoors, .. } => {
            upkeep || decay_indoors || super::outside::is_outside(world, e)
        }
    }
}

fn set_state(world: &mut World, e: Entity, s: DecayState) {
    if let Some(mut d) = world.get_mut::<DecayState>(e) {
        *d = s;
    }
}

/// `HasParent`: only restored entities are parented here (a monument's reactive targets).
fn has_parent(world: &World, e: Entity) -> bool {
    world.get::<crate::entity::saved::Restored>(e).and_then(|r| r.0.parent.as_deref()).is_some_and(|p| p.uid.0 != 0)
}

/// port: DecayEntity.OnDecay — no prefab has `DecayPoint`s, which only count with `decay.upkeep`
/// off.
#[crate::probe::hit]
pub fn base_on_decay(world: &mut World, e: Entity, delta: f32) {
    let now = crate::determinism::start::time(world);
    let Some(mut s) = world.get::<DecayState>(e).copied() else { return };
    s.last_decay_tick = now;
    set_state(world, e, s);
    let Some(k) = kind(world, e).filter(|&k| !has_parent(world, e) && should_decay(world, e, k)) else { return };
    let cv = world.resource::<ServerConfig>().upkeep.clone();
    let num = delta * cv.scale;
    let g = block_grade(world, e);
    if cv.upkeep {
        s.upkeep_timer += num;
        if s.upkeep_timer > 0.0 {
            // TODO: high walls re-attach (`AttachToBuilding(null)`) when not under their cupboard.
            if let Some(tc) = entity_privilege(world, e) {
                set_state(world, e, s);
                let bought =
                    super::upkeep::purchase_upkeep_time(world, tc, e, s.upkeep_timer.max(600.0));
                s.upkeep_timer -= bought;
            }
        }
        if s.upkeep_timer < 1.0 {
            set_state(world, e, s);
            heal(world, e, k, delta, g, &cv);
            return;
        }
        s.upkeep_timer = 1.0;
    }
    s.decay_timer += num;
    set_state(world, e, s);
    if s.decay_timer < k.delay(&cv, g) {
        return;
    }
    let mut scale = 1.0;
    if cv.upkeep && !super::outside::is_outside(world, e) {
        scale *= cv.upkeep_inside_decay_scale;
    }
    if scale > 0.0 {
        let duration = legacy_shelter::decay_duration(world, e, k.duration(&cv, g));
        let amount = num / duration * max_health(world, e);
        hurt_decay(world, e, amount * scale * s.variance, None, true);
    }
}

/// `Heal(MaxHealth() × decayDeltaTime / duration × healScale)` when hurt and not attacked for
/// 600 s.
fn heal(
    world: &mut World,
    e: Entity,
    k: DecayKind,
    delta: f32,
    g: Option<i32>,
    cv: &super::convars::UpkeepConvars,
) {
    let max = max_health(world, e);
    let Some(c) = world.get::<Combat>(e).copied() else {
        return;
    };
    let scale = k.heal_scale(cv);
    if max <= 0.0
        || c.health / max >= 1.0
        || scale <= 0.0
        || seconds_since_attacked(world, e) <= 600.0
    {
        return;
    }
    let duration = legacy_shelter::decay_duration(world, e, k.duration(cv, g));
    let amount = max * (delta / duration * scale);
    set_health(world, e, (c.health + amount).mono_clamp(0.0, max));
    world.entity_mut(e).insert(crate::entity::NetworkDirty);
}

/// port: BaseCombatEntity.Hurt(float,DamageType,BaseEntity,bool) — `DamageType.Decay`, through the
/// shared hurt path; a death runs `OnDied` (a storage's items, the debris, `Kill(Gib)`).
#[crate::probe::hit]
pub fn hurt_decay(world: &mut World, e: Entity, amount: f32, attacker: Option<Entity>, use_protection: bool) {
    let at: Vec3 = crate::entity::bounds::position(world, e).unwrap_or(v3(0.0, 0.0, 0.0));
    let decay = crate::truth::fields::damage_type("Decay").unwrap_or(19);
    let mut info = crate::combat::hit::HitInfo::new_damage(attacker, e, decay, amount, at, Vec3::ZERO);
    info.use_protection = use_protection;
    if crate::combat::structure::hurt(world, e, &mut info) == crate::combat::hurt::Outcome::Died {
        crate::melee::on_died(world, e, &info);
    }
}

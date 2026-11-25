//! `BaseCombatEntity` health, life state and noise (BaseCombatEntity.cs:226-262, 683-701,
//! 873-880, 970-975, 1023-1066, 1172-1210). Breadth pass: unwired; `combat::state` /
//! `combat::hurt` stay what systems call.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;

use super::hurt::{Combat, LastAttacked, set_dead};
use super::state::{health, set_any_health};
use crate::entity::NetworkDirty;
use crate::entity::player::{Player, life};
use crate::sim::SimTime;

/// `BaseCombatEntity._maxHealth` / `maxHealthOverride` once code set them (`InitializeHealth`,
/// `SetMaxHealth`, `OverrideMaxHealth`); absent = the prefab's (`privilege::decay::max_health`).
#[derive(Component, Debug, Clone, Copy, Default, PartialEq)]
pub struct MaxHealthState {
    pub max: Option<f32>,
    pub max_override: f32,
}

/// port: BaseCombatEntity.MaxHealth — the override when positive, else `_maxHealth`.
#[crate::probe::hit]
pub fn max_health(world: &World, e: Entity) -> f32 {
    let s = world.get::<MaxHealthState>(e).copied().unwrap_or_default();
    if s.max_override > 0.0 {
        return s.max_override;
    }
    s.max.unwrap_or_else(|| crate::privilege::decay::max_health(world, e))
}

/// port: BaseCombatEntity.get_healthFraction — `Health() / MaxHealth()` (NaN or ∞ at max 0, as vanilla).
#[crate::probe::hit]
pub fn health_fraction(world: &World, e: Entity) -> f32 {
    health(world, e) / max_health(world, e)
}

/// port: BaseCombatEntity.get_health
#[crate::probe::hit]
pub fn get_health(world: &World, e: Entity) -> f32 {
    health(world, e)
}

/// port: BaseCombatEntity.set_health — clamped to `[0, MaxHealth()]`; a change runs the virtual
/// `OnHealthChanged`: a player's and the overrides' run from `state::set_any_health` / their own
/// systems, the base one here for every other type.
#[crate::probe::hit]
pub fn set_health(world: &mut World, e: Entity, value: f32) {
    let old = health(world, e);
    set_any_health(world, e, mathf_clamp(value, 0.0, max_health(world, e)));
    let new = health(world, e);
    if new != old && world.get::<Player>(e).is_none() && !overrides_on_health_changed(world, e) {
        on_health_changed(world, e, old, new);
    }
}

/// Vanilla's `OnHealthChanged` overrides below BaseCombatEntity (26139947; BasePlayer runs on the player path).
const ON_HEALTH_CHANGED_OVERRIDES: &[&str] = &[
    "AttackHelicopter",
    "BaseVehicleModule",
    "BatteringRam",
    "BatteringRamHead",
    "BoatBuildingBlock",
    "BradleyAPC",
    "BuildingBlock",
    "HotAirBalloon",
    "MonumentBlocker",
    "ScrapTransportHelicopter",
    "StagedResourceEntity",
    "VehicleModuleEngine",
];

fn overrides_on_health_changed(world: &World, e: Entity) -> bool {
    ON_HEALTH_CHANGED_OVERRIDES.iter().any(|c| crate::deployable::ctx::is(world, e, c))
}

/// `Mathf.Clamp`: never panics (a max below the min wins), NaN passes through.
fn mathf_clamp(v: f32, min: f32, max: f32) -> f32 {
    if v < min {
        min
    } else if v > max {
        max
    } else {
        v
    }
}

/// port: BaseCombatEntity.OnHealthChanged — empty on BaseCombatEntity.
#[crate::probe::hit]
pub fn on_health_changed(_world: &mut World, _e: Entity, _oldvalue: f32, _newvalue: f32) {}

/// port: BaseCombatEntity.SetHealth — on a change, then `SendNetworkUpdate`.
#[crate::probe::hit]
pub fn set_health_and_send(world: &mut World, e: Entity, hp: f32) {
    if health(world, e) != hp {
        set_health(world, e, hp);
        world.entity_mut(e).insert(NetworkDirty);
    }
}

fn write_raw(world: &mut World, e: Entity, hp: f32) {
    if let Some(mut p) = world.get_mut::<Player>(e) {
        p.health = hp;
    } else {
        super::hurt::set_health(world, e, hp);
    }
}

fn set_alive(world: &mut World, e: Entity) {
    if let Some(mut p) = world.get_mut::<Player>(e) {
        p.lifestate = life::ALIVE;
    } else if world.get::<Combat>(e).is_some() {
        set_dead(world, e, false);
    }
}

/// port: BaseCombatEntity.InitializeHealth — both values raw (no clamp, no callback), alive.
#[crate::probe::hit]
pub fn initialize_health(world: &mut World, e: Entity, newhealth: f32, newmax: f32) {
    let mut ent = world.entity_mut(e);
    ent.insert_if_new(MaxHealthState::default());
    if let Some(mut s) = ent.get_mut::<MaxHealthState>() {
        s.max = Some(newmax);
    }
    write_raw(world, e, newhealth);
    set_alive(world, e);
}

/// port: BaseCombatEntity.StartMaxHealth — `StartHealth()`.
#[crate::probe::hit]
pub fn start_max_health(world: &World, prefab_id: u32, info: &crate::truth::PrefabInfo) -> f32 {
    super::hurt::start_health(world, prefab_id, info)
}

/// port: BaseCombatEntity.ServerInit — `ResetLifeStateOnSpawn`: start health and max, alive.
/// TODO(exact): `propDirection` (ours reads DirectionProperties in `hurt`), and
/// `ResetLifeStateOnSpawn` false after a load (`hurt`'s restore path).
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity, reset_life_state: bool) {
    let Some(prefab) = world.get::<crate::entity::Networkable>(e).map(|n| n.prefab_id) else { return };
    let Some(info) = world.resource::<crate::truth::Prefabs>().get(prefab).cloned() else { return };
    if reset_life_state {
        let start = super::hurt::start_health(world, prefab, &info);
        let max = start_max_health(world, prefab, &info);
        initialize_health(world, e, start, max);
    }
}

/// port: BaseCombatEntity.SetMaxHealth — `_health` clamped down raw, then `SendNetworkUpdate`.
#[crate::probe::hit]
pub fn set_max_health(world: &mut World, e: Entity, new_max: f32) {
    let mut ent = world.entity_mut(e);
    ent.insert_if_new(MaxHealthState::default());
    if let Some(mut s) = ent.get_mut::<MaxHealthState>() {
        s.max = Some(new_max);
    }
    let hp = health(world, e).min(new_max);
    write_raw(world, e, hp);
    world.entity_mut(e).insert(NetworkDirty);
}

/// port: BaseCombatEntity.OverrideMaxHealth — `clamp_health` lowers health through the setter.
#[crate::probe::hit]
pub fn override_max_health(world: &mut World, e: Entity, value: f32, send: bool, clamp_health: bool) {
    let mut ent = world.entity_mut(e);
    ent.insert_if_new(MaxHealthState::default());
    if let Some(mut s) = ent.get_mut::<MaxHealthState>() {
        s.max_override = value;
    }
    if clamp_health && health(world, e) > max_health(world, e) {
        let m = max_health(world, e);
        set_health(world, e, m);
    }
    if send {
        world.entity_mut(e).insert(NetworkDirty);
    }
}

/// port: BaseCombatEntity.IsDead — `lifestate == Dead`.
#[crate::probe::hit]
pub fn is_dead(world: &World, e: Entity) -> bool {
    super::state::is_dead(world, e)
}

/// port: BaseCombatEntity.IsAlive — `lifestate == Alive`.
#[crate::probe::hit]
pub fn is_alive(world: &World, e: Entity) -> bool {
    !super::state::is_dead(world, e)
}

/// port: BaseCombatEntity.set_LastAttackedDir
#[crate::probe::hit]
pub fn set_last_attacked_dir(world: &mut World, e: Entity, value: PVec3) {
    super::state::state(world, e).last_attacked_dir = super::state::attacked_dir(value);
}

/// port: BaseCombatEntity.ResetState — `base.ResetState()`, then health to `MaxHealth()` (through the
/// setter, before the override clears), override 0, `_maxHealth` back to the prefab's, attack times cleared.
/// TODO(exact): `baseProtection`, `lastAttacker`/`lastDealtDamageTo`, `lastDealtDamageTime`.
#[crate::probe::hit]
pub fn reset_state(world: &mut World, e: Entity) {
    crate::entity::networkable_port::base_entity_reset_state(world, e);
    let m = max_health(world, e);
    set_health(world, e, m);
    let mut ent = world.entity_mut(e);
    ent.remove::<MaxHealthState>();
    ent.remove::<LastAttacked>();
    if let Some(mut s) = ent.get_mut::<super::state::CombatState>() {
        s.last_attacked_dir = None;
    }
}

/// port: BaseCombatEntity.DestroyShared — `UpdateSurroundingsOnDestroy`, unless a PlayerBoat
/// killed for edit mode. TODO(exact): `BaseEntity.DestroyShared` first; `KilledForEditMode` (ours
/// has no boat building edit mode: never).
#[crate::probe::hit]
pub fn destroy_shared(world: &mut World, e: Entity) {
    crate::stability::queue::update_surroundings_on_destroy(world, e);
}

/// `BaseCombatEntity.ActionVolume`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ActionVolume {
    #[default]
    Quiet,
    Normal,
    Loud,
}

/// `BaseCombatEntity.LastNoisePosition` / `LastNoiseVolume` / `lastNoiseTime`.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct Noise {
    pub position: PVec3,
    pub volume: ActionVolume,
    pub time: f32,
}

/// port: BaseCombatEntity.MakeNoise
#[crate::probe::hit]
pub fn make_noise(world: &mut World, e: Entity, position: PVec3, loudness: ActionVolume) {
    let time = world.resource::<SimTime>().seconds();
    world.entity_mut(e).insert(Noise { position, volume: loudness, time });
}

/// port: BaseCombatEntity.set_LastNoisePosition
#[crate::probe::hit]
pub fn set_last_noise_position(world: &mut World, e: Entity, position: PVec3) {
    let time = world.get::<Noise>(e).map_or(f32::NEG_INFINITY, |n| n.time);
    let volume = world.get::<Noise>(e).map_or_else(ActionVolume::default, |n| n.volume);
    world.entity_mut(e).insert(Noise { position, volume, time });
}

/// port: BaseCombatEntity.set_LastNoiseVolume
#[crate::probe::hit]
pub fn set_last_noise_volume(world: &mut World, e: Entity, volume: ActionVolume) {
    let n = world.get::<Noise>(e).copied();
    let (position, time) = n.map_or((PVec3::ZERO, f32::NEG_INFINITY), |n| (n.position, n.time));
    world.entity_mut(e).insert(Noise { position, volume, time });
}

/// port: BaseCombatEntity.get_TimeSinceLastNoise — `Time.time - lastNoiseTime`. TODO(exact):
/// `lastNoiseTime`'s initial value (field default 0 → time since start).
#[crate::probe::hit]
pub fn time_since_last_noise(world: &World, e: Entity) -> f32 {
    let last = world.get::<Noise>(e).map_or(0.0, |n| n.time);
    world.resource::<SimTime>().seconds() - last
}

/// `BaseCombatEntity.faction`.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Faction(pub i32);

/// port: BaseCombatEntity.GetFaction — TODO(exact): the prefab's serialized `faction` (0 = Default).
#[crate::probe::hit]
pub fn get_faction(world: &World, e: Entity) -> i32 {
    world.get::<Faction>(e).map_or(0, |f| f.0)
}

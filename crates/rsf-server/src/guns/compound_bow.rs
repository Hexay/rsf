//! `CompoundBowWeapon`: a held string's bonus on the arrow's damage, range and speed. Walking eats it, and a string held
//! too long wears the bow. State: `ReloadState`. Mono computes in double and rounds at each store or argument.

use bevy_ecs::prelude::*;

use super::magazine::weapon_fields;
use super::reload::ReloadState;
use crate::entity::held::{Held, entity_flags, owner_item_lose_condition, owner_player};
use crate::entity::invoke::Invoke;
use crate::entity::invoke_lockstep::{cancel, invoke_repeating, rearm};
use crate::truth::bow_string::BowString;
use crate::truth::projectile::WeaponFields;
use rsf_unity::mathf::clamp01;

/// `CompoundBowWeapon.RPC_StringHoldStatus`
pub const STRING_HOLD_STATUS: u32 = 618_693_016;
/// `conditionLossCheckTickRate`, `serverMovementCheckTickRate`, s
const CONDITION_LOSS_CHECK_TICK_RATE: f32 = 0.5;
const SERVER_MOVEMENT_CHECK_TICK_RATE: f32 = 0.1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BowTick {
    ServerMovementCheck,
    UpdateConditionLoss,
}

impl BowTick {
    const ALL: [Self; 2] = [Self::ServerMovementCheck, Self::UpdateConditionLoss];

    pub fn method(self) -> &'static str {
        match self {
            Self::ServerMovementCheck => "CompoundBowWeapon.ServerMovementCheck",
            Self::UpdateConditionLoss => "CompoundBowWeapon.UpdateConditionLoss",
        }
    }

    pub fn period(self) -> f32 {
        match self {
            Self::ServerMovementCheck => SERVER_MOVEMENT_CHECK_TICK_RATE,
            Self::UpdateConditionLoss => CONDITION_LOSS_CHECK_TICK_RATE,
        }
    }
}

pub fn string(world: &World, w: Entity) -> Option<BowString> {
    weapon_fields(world, w)?.bow_string
}

fn set_hold_start(world: &mut World, w: Entity, at: f32) {
    if let Some(mut s) = world.get_mut::<ReloadState>(w) {
        s.string_hold_time_start = at;
    }
}

/// port: CompoundBowWeapon.RPC_StringHoldStatus
#[crate::probe::hit]
pub fn rpc_string_hold_status(world: &mut World, w: Entity, held: bool) {
    let at = if held { crate::determinism::start::time(world) } else { 0.0 };
    set_hold_start(world, w, at);
}

/// port: CompoundBowWeapon.OnHeldChanged — after the base's.
#[crate::probe::hit]
pub fn on_held_changed(world: &mut World, w: Entity) {
    if string(world, w).is_none() {
        return;
    }
    if world.get::<Held>(w).is_some_and(|h| h.flags & entity_flags::DISABLED != 0) {
        for t in BowTick::ALL {
            cancel(world, w, Invoke::Bow(t));
        }
        set_hold_start(world, w, 0.0);
    } else {
        for t in BowTick::ALL {
            invoke_repeating(world, w, Invoke::Bow(t), 0.0, t.period());
        }
    }
}

pub fn run(world: &mut World, w: Entity, tick: BowTick) {
    rearm(world, w, Invoke::Bow(tick), tick.period());
    match tick {
        BowTick::ServerMovementCheck => server_movement_check(world, w),
        BowTick::UpdateConditionLoss => update_condition_loss(world, w),
    }
}

pub fn run_method(world: &mut World, w: Entity, method: &str) -> bool {
    let tick = BowTick::ALL.into_iter().find(|t| t.method() == method);
    tick.map(|t| run(world, w, t)).is_some()
}

/// port: CompoundBowWeapon.ServerMovementCheck
#[crate::probe::hit]
fn server_movement_check(world: &mut World, w: Entity) {
    update_movement_penalty(world, w, SERVER_MOVEMENT_CHECK_TICK_RATE);
}

/// port: CompoundBowWeapon.UpdateMovementPenalty
#[crate::probe::hit]
fn update_movement_penalty(world: &mut World, w: Entity, delta: f32) {
    let (Some(b), Some(owner)) = (string(world, w), owner_player(world, w)) else { return };
    let moving = crate::entity::estimated::get(world, owner).speed > 0.1;
    let Some(mut s) = world.get_mut::<ReloadState>(w) else { return };
    let (penalty, delta) = (f64::from(s.movement_penalty), f64::from(delta));
    let next = if moving {
        penalty + delta * (1.0 / f64::from(b.movement_penalty_ramp_up_time))
    } else {
        penalty - delta * (1.0 / f64::from(b.hold_duration_max))
    };
    s.movement_penalty = clamp01(next as f32);
}

/// port: CompoundBowWeapon.UpdateConditionLoss
#[crate::probe::hit]
fn update_condition_loss(world: &mut World, w: Entity) {
    let (Some(b), Some(s)) = (string(world, w), world.get::<ReloadState>(w).copied()) else { return };
    let held = f64::from(crate::determinism::start::time(world)) - f64::from(s.string_hold_time_start);
    if s.string_hold_time_start != 0.0
        && held > f64::from(b.condition_loss_held_delay)
        && get_string_bonus_scale(world, w, &b) > 0.0
    {
        owner_item_lose_condition(world, w, CONDITION_LOSS_CHECK_TICK_RATE * b.condition_loss_per_second_held);
    }
}

/// port: CompoundBowWeapon.DidAttackServerside — the base's is empty.
#[crate::probe::hit]
pub fn did_attack_serverside(world: &mut World, w: Entity) {
    set_hold_start(world, w, 0.0);
}

/// port: CompoundBowWeapon.GetStringBonusScale
#[crate::probe::hit]
fn get_string_bonus_scale(world: &World, w: Entity, b: &BowString) -> f32 {
    let Some(s) = world.get::<ReloadState>(w).filter(|s| s.string_hold_time_start != 0.0) else { return 0.0 };
    let held = f64::from(crate::determinism::start::time(world)) - f64::from(s.string_hold_time_start);
    let drawn = clamp01((held / f64::from(b.hold_duration_max)) as f32);
    clamp01((f64::from(drawn) - f64::from(s.movement_penalty)) as f32)
}

fn scaled(world: &World, w: Entity, f: &WeaponFields, get_max: bool, of: fn(&WeaponFields, &BowString) -> (f32, f32)) -> Option<f32> {
    let b = f.bow_string?;
    let num = if get_max { 1.0 } else { get_string_bonus_scale(world, w, &b) };
    let (base, bonus) = of(f, &b);
    Some((f64::from(base) + f64::from(bonus) * f64::from(num)) as f32)
}

/// port: CompoundBowWeapon.GetDamageScale — `None`: no compound bow.
#[crate::probe::hit]
pub fn get_damage_scale(world: &World, w: Entity, f: &WeaponFields, get_max: bool) -> Option<f32> {
    scaled(world, w, f, get_max, |f, b| (f.damage_scale, b.bonus_damage))
}

/// port: CompoundBowWeapon.GetDistanceScale
#[crate::probe::hit]
pub fn get_distance_scale(world: &World, w: Entity, f: &WeaponFields, get_max: bool) -> Option<f32> {
    scaled(world, w, f, get_max, |f, b| (f.distance_scale, b.bonus_distance))
}

/// port: CompoundBowWeapon.GetProjectileVelocityScale
#[crate::probe::hit]
pub fn get_projectile_velocity_scale(world: &World, w: Entity, f: &WeaponFields, get_max: bool) -> Option<f32> {
    scaled(world, w, f, get_max, |f, b| (f.projectile_velocity_scale, b.bonus_velocity))
}

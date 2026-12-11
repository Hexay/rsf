//! `RidableHorse.HorseDecay` on vanilla's recorded runs (clock `horse_decay`, else the probed
//! `IsOutside` of an older capture). Horses are not run (`vehicle::excluded`): the decay lands on
//! their dormant save record, or on the entity a window replay restored ([`Target`]).

use bevy_ecs::prelude::*;
use crate::math::unity::builtins::euler3 as euler;
use rsf_physics::vanilla::Obb;
use rsf_physics::{Vec3, v3};
use rsf_proto::generated::protobuf::Entity as ProtoEntity;

use super::pins::Tick;
use crate::base::flags;
use crate::persist::save_list::SaveList;
use crate::truth::Prefabs;
use crate::truth::horse::HorseBreeds;

/// `ridablehorse.decayminutes`.
const DECAY_MINUTES: f32 = 180.0;
/// `RidableHorse.IsForSale`.
const FOR_SALE: i32 = flags::RESERVED2;

/// port: RidableHorse.HorseDecay — the gate's unsaved times (lastRiddenTime, lastEatTime,
/// nextDecayTime) and `MaxHealth` (breed data is not in the truth) come with the tick. `Hurt`
/// without protection: Decay is not scaled, so it is `health -= amount` (a death is not modelled).
#[crate::probe::hit]
pub fn decay(world: &mut World, uid: u64, tick: &Tick) {
    let (Some(now), Some(max), Some(times)) = (tick.tt.map(f32::from_bits), tick.max.map(f32::from_bits), tick.unsaved) else {
        return;
    };
    let [ridden, eaten, next] = times.map(f32::from_bits);
    let Some((target, rec)) = record(world, uid) else { return };
    let (Some(health), Some(b)) = (rec.base_combat.as_deref().map(|c| c.health), rec.base_entity.as_deref()) else {
        return;
    };
    if health / max == 0.0 || now < ridden + 600.0 || now < eaten + 600.0 || b.flags & FOR_SALE != 0 || now < next {
        return;
    }
    let outside = crate::privilege::outside::is_outside_point(world, center(world, &rec));
    hurt(world, target, health, max, outside);
}

/// Where a horse's or balloon's decay lands: its dormant record, else the entity a window restored.
pub(super) enum Target {
    Dormant(u64),
    Live(Entity),
}

pub(super) fn record(world: &mut World, uid: u64) -> Option<(Target, ProtoEntity)> {
    if let Some(r) = world.get_resource_mut::<SaveList>().and_then(|mut l| l.dormant_mut(uid).cloned()) {
        return Some((Target::Dormant(uid), r));
    }
    let e = super::entity(world, uid)?;
    let time = world.resource::<crate::sim::SimTime>().seconds();
    let rec = crate::entity::save::save(world, e, crate::entity::save::SaveInfo::disk(time, 0))?;
    Some((Target::Live(e), rec))
}

/// `Hurt(amount, Decay, useProtection: false)`; on a dormant record `health -= amount` (a death is
/// not modelled).
pub(super) fn hurt_target(world: &mut World, target: Target, health: f32, amount: f32) {
    match target {
        Target::Dormant(uid) => {
            if let Some(mut l) = world.get_resource_mut::<SaveList>()
                && let Some(c) = l.dormant_mut(uid).and_then(|r| r.base_combat.as_deref_mut())
            {
                c.health = (health - amount).max(0.0);
            }
        }
        Target::Live(e) => crate::privilege::decay::hurt_decay(world, e, amount, Some(e), false),
    }
}

/// A dormant horse's `HorseDecay` past its gate, from its probed `IsOutside` (an older capture
/// without ClockTap's `horse_decay`): `MaxHealth` = `maxHealthOverride`, else the breed's.
pub fn decay_recorded(world: &mut World, uid: u64, outside: bool) -> bool {
    let Some((target, rec)) = record(world, uid) else { return false };
    let prefab = rec.base_networkable.as_deref().map_or(0, |n| n.prefab_id);
    if !world.resource::<Prefabs>().get(prefab).is_some_and(|p| p.is("RidableHorse")) {
        return false;
    }
    let Some(c) = rec.base_combat.as_deref() else { return true };
    let breed = rec.horse.as_deref().map_or(0, |h| h.breed_index);
    let max = if c.max_health_override > 0.0 { Some(c.max_health_override) } else { world.get_resource::<HorseBreeds>().and_then(|b| b.max_health(breed)) };
    match max {
        Some(max) => hurt(world, target, c.health, max, outside),
        None => tracing::debug!("horse {uid}: no truth horse.json breed {breed}, decay skipped"),
    }
    true
}

/// `Hurt(MaxHealth × (1 / decayminutes) × (outside ? 0.5 : 1), Decay, useProtection: false)`.
fn hurt(world: &mut World, target: Target, health: f32, max: f32, outside: bool) {
    let scale = if outside { 0.5 } else { 1.0 };
    hurt_target(world, target, health, max * (1.0 / DECAY_MINUTES) * scale);
}

/// `WorldSpaceBounds().ToBounds().center` of a root record.
fn center(world: &World, rec: &ProtoEntity) -> Vec3 {
    let b = rec.base_entity.as_deref().map_or_else(Default::default, Clone::clone);
    let pos = v3(b.pos.x, b.pos.y, b.pos.z);
    let prefab = rec.base_networkable.as_deref().map_or(0, |n| n.prefab_id);
    match world.resource::<Prefabs>().get(prefab).and_then(|p| p.bounds) {
        Some(bounds) => Obb::new(pos, v3(1.0, 1.0, 1.0), euler(b.rot.x, b.rot.y, b.rot.z), bounds).position,
        None => pos,
    }
}

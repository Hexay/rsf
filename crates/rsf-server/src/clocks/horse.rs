//! `RidableHorse.HorseDecay` on vanilla's recorded runs (clock `horse_decay`). Horses are not run
//! (`vehicle::excluded`): the decay lands on their dormant save record.

use bevy_ecs::prelude::*;
use rsf_physics::math::unity::euler;
use rsf_physics::vanilla::Obb;
use rsf_physics::{Vec3, v3};
use rsf_proto::generated::protobuf::Entity as ProtoEntity;

use super::pins::Tick;
use crate::base::flags;
use crate::persist::save_list::SaveList;
use crate::truth::Prefabs;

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
    let Some(rec) = world.get_resource_mut::<SaveList>().and_then(|mut l| l.dormant_mut(uid).cloned()) else {
        return;
    };
    let (Some(health), Some(b)) = (rec.base_combat.as_deref().map(|c| c.health), rec.base_entity.as_deref()) else {
        return;
    };
    if health / max == 0.0 || now < ridden + 600.0 || now < eaten + 600.0 || b.flags & FOR_SALE != 0 || now < next {
        return;
    }
    let scale = if crate::privilege::outside::is_outside_point(world, center(world, &rec)) { 0.5 } else { 1.0 };
    let left = (health - max * (1.0 / DECAY_MINUTES) * scale).max(0.0);
    if let Some(mut l) = world.get_resource_mut::<SaveList>()
        && let Some(c) = l.dormant_mut(uid).and_then(|r| r.base_combat.as_deref_mut())
    {
        c.health = left;
    }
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

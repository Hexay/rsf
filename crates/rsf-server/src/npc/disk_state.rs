//! A restored NPC's disk-only `basePlayer` state (inventory, metabolism) lives in its loaded
//! record (`persist::disk::DiskOnly`, saved back by `persist::disk::npc_player`); the writes the
//! server makes to it.

use bevy_ecs::prelude::*;
use crate::math::cast::MonoClamp;
use rsf_proto::generated::protobuf::BasePlayer;

use crate::combat::damage;
use crate::combat::hit::HitInfo;
use crate::persist::disk::DiskOnly;

/// `PlayerMetabolism.bleeding`'s max (`MetabolismAttribute`, no bonus).
const BLEEDING_MAX: f32 = 100.0;

fn disk_player(world: &mut World, e: Entity) -> Option<&mut BasePlayer> {
    world.get_mut::<DiskOnly>(e)?.into_inner().0.base_player.as_deref_mut()
}

/// port: BasePlayer.OnAttacked's bleeding for an NPC — `bleeding.Add(total * 0.2)` (no
/// modifiers, never wounded or immortal), dead or not.
#[crate::probe::hit]
pub fn add_bleeding(world: &mut World, e: Entity, info: &HitInfo) {
    let d = &info.damage_types;
    if d.total() <= 0.0 || d.has(damage::BLEEDING) || !d.is_bleed_causing() || d.has(damage::BEE_STING) {
        return;
    }
    let add = d.total() * 0.2;
    if let Some(m) = disk_player(world, e).and_then(|bp| bp.metabolism.as_deref_mut()) {
        m.bleeding = (m.bleeding + add).mono_clamp(0.0, BLEEDING_MAX);
    }
}

/// `npc::corpse::strip`'s saved containers.
pub fn strip(world: &mut World, e: Entity) {
    let Some(inv) = disk_player(world, e).and_then(|bp| bp.inventory.as_deref_mut()) else { return };
    for c in [inv.inv_main.as_deref_mut(), inv.inv_belt.as_deref_mut(), inv.inv_wear.as_deref_mut()].into_iter().flatten() {
        c.contents.clear();
    }
}

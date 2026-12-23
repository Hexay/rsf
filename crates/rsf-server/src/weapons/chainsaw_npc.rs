//! `Chainsaw` in an NPC's hands: `ServerNPCStart` (a scarecrow's `EquipWeapon`), `ServerUse` and its
//! `DelayedStopAttack`, `ServerUse_OnHit`. Its ticks burn no fuel (`ReduceAmmo`).

use bevy_ecs::prelude::*;

use super::{Mode, do_reload, enable_hit_effect, engine_on, owner_is_npc, set_attack_status, set_engine_status};
use crate::entity::Networkable;
use crate::entity::invoke::Invoke;
use crate::entity::invoke_lockstep::invoke;
use crate::truth::Prefabs;

fn is_chainsaw(world: &World, w: Entity) -> bool {
    super::fields(world, w).is_some()
}

/// port: Chainsaw.ServerNPCStart — only with the engine off and an NPC owner.
#[crate::probe::hit]
pub fn server_npc_start(world: &mut World, w: Entity) {
    if !is_chainsaw(world, w) || engine_on(world, w) || !owner_is_npc(world, w) {
        return;
    }
    do_reload(world, w);
    set_engine_status(world, w, true, Mode::Flags);
}

/// port: Chainsaw.ServerUse — BaseMelee's (even one its cooldown refuses), then attacking until
/// `DelayedStopAttack`.
#[crate::probe::hit]
pub fn server_use(world: &mut World, w: Entity) {
    crate::npc::brain::melee_server_use(world, w);
    set_attack_status(world, w, true, Mode::Flags);
    let prefab = world.get::<Networkable>(w).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id));
    let spacing = prefab.and_then(|p| p.fields.npc.ai_attack).map_or(0.0, |a| a.attack_spacing);
    invoke(world, w, Invoke::ChainsawDelayedStopAttack, spacing + 0.5);
}

/// port: Chainsaw.DelayedStopAttack
#[crate::probe::hit]
pub fn delayed_stop_attack(world: &mut World, w: Entity) {
    set_attack_status(world, w, false, Mode::Flags);
}

/// port: Chainsaw.ServerUse_OnHit
#[crate::probe::hit]
pub fn server_use_on_hit(world: &mut World, w: Entity, hit_material: u32) {
    if is_chainsaw(world, w) {
        enable_hit_effect(world, w, hit_material);
    }
}

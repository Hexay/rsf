//! BasePlayer's loot radiation: while a loot panel is open, its containers' radioactive material
//! doses the looter every second. Each dose goes through `ApplyChange`, so even a zero dose
//! marks the metabolism dirty and the next `ServerUpdate` sends a full `Save`.

use bevy_ecs::prelude::*;

use super::invoke::Invoke;
use super::invoke_lockstep::{cancel, invoke_repeating, pending};
use super::player::{Player, flags, life};

pub const INFLICT: &str = "BasePlayer.InflictRadsFromContainer";
pub const CHECK: &str = "BasePlayer.CheckRadsInContainer";
pub const INFLICT_PERIOD: f32 = 1.0;
pub const CHECK_PERIOD: f32 = 2500.0;

/// `Radiation.water_loot_damage` (default true; not a convar of ours).
const WATER_LOOT_DAMAGE: bool = true;
/// `Radiation.MaterialToRadsRatio`.
const MATERIAL_TO_RADS_RATIO: f32 = 0.0044;

/// `hasOpenedLoot` and `containerRads`.
#[derive(Debug, Clone, Copy, Default)]
pub struct LootRads {
    pub opened: bool,
    pub container_rads: f32,
}

fn rads(world: &World, player: Entity) -> Option<LootRads> {
    world.get::<Player>(player).map(|p| p.loot_rads)
}

fn set(world: &mut World, player: Entity, f: impl FnOnce(&mut LootRads)) {
    if let Some(mut p) = world.get_mut::<Player>(player) {
        f(&mut p.loot_rads);
    }
}

/// port: BasePlayer.RadioactiveLootCheck — `radiationCheckContainers` are the panel's
/// (`Looting.containers`), read by `CheckRadsInContainer`.
#[crate::probe::hit]
pub fn radioactive_loot_check(world: &mut World, player: Entity) {
    has_opened_loot(world, player);
}

/// port: BasePlayer.HasOpenedLoot
#[crate::probe::hit]
fn has_opened_loot(world: &mut World, player: Entity) {
    if !WATER_LOOT_DAMAGE {
        return;
    }
    set(world, player, |r| r.opened = true);
    check_rads_in_container(world, player);
    inflict_rads_from_container(world, player);
    if !pending(world, player, Invoke::CheckRads) {
        invoke_repeating(world, player, Invoke::CheckRads, 1.0, CHECK_PERIOD);
    }
    if !pending(world, player, Invoke::InflictRads) {
        invoke_repeating(world, player, Invoke::InflictRads, 1.0, INFLICT_PERIOD);
    }
}

/// Ours' clock's run of the two repeats (lockstep's handler repeats them itself), re-armed first
/// on the fired due's phase as `InvokeHandlerBase.DoTick` does.
pub fn run_on_clock(world: &mut World, player: Entity, kind: Invoke, at: f32) {
    let now = world.resource::<crate::sim::SimTime>().seconds();
    if kind == Invoke::InflictRads {
        super::invoke::repeat_in(world, player, kind, at + INFLICT_PERIOD - now);
        inflict_rads_from_container(world, player);
    } else {
        super::invoke::repeat_in(world, player, kind, at + CHECK_PERIOD - now);
        check_rads_in_container(world, player);
    }
}

/// port: BasePlayer.HasClosedLoot
#[crate::probe::hit]
pub fn has_closed_loot(world: &mut World, player: Entity) {
    cancel(world, player, Invoke::InflictRads);
    set(world, player, |r| r.opened = false);
}

/// port: BasePlayer.InflictRadsFromContainer
#[crate::probe::hit]
pub fn inflict_rads_from_container(world: &mut World, player: Entity) {
    let Some(r) = rads(world, player).filter(|_| WATER_LOOT_DAMAGE) else { return };
    if r.opened {
        apply_radiation(world, player, r.container_rads, true);
    } else {
        cancel(world, player, Invoke::CheckRads);
        cancel(world, player, Invoke::InflictRads);
    }
}

/// port: BasePlayer.CheckRadsInContainer
#[crate::probe::hit]
pub fn check_rads_in_container(world: &mut World, player: Entity) {
    if !rads(world, player).is_some_and(|r| r.opened) {
        return;
    }
    // TODO(exact): ours' items carry no `radioactivity`, so every container's material is 0.
    let material = 0.0f32;
    set(world, player, |r| r.container_rads = material * MATERIAL_TO_RADS_RATIO * 0.05);
}

/// port: BasePlayer.ApplyRadiation
#[crate::probe::hit]
pub fn apply_radiation(world: &mut World, player: Entity, rads_amount: f32, protection: bool) {
    let Some(p) = world.get::<Player>(player) else { return };
    if p.lifestate != life::ALIVE || p.has(flags::SLEEPING) || super::player_flags::in_safe_zone(world, player) {
        return;
    }
    let num = if protection {
        let prot = crate::metabolism::radiation::radiation_protection(world, player);
        crate::world::statics_port::get_radiation_after_protection(rads_amount, prot)
    } else {
        rads_amount.max(0.0)
    };
    if world.get::<crate::metabolism::Metabolism>(player).is_some() {
        crate::metabolism::player_core::apply_change(world, player, crate::metabolism::Kind::Radiation, num);
    }
}

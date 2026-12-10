//! Harmony routes of entity methods (docs/server/PLUGINS-HARMONY.md), as `route.rs`. Slots:
//! BaseMountable.MountPlayer (gate on the seat) `other` = the player's net id; BaseOven.SVSwitch
//! (gate on the oven) `other` = the RPC's player, `i[0]` = the bit its `msg.read` holds;
//! Cow.TryMilk (gate on the cow) `other` = the player, `f[0]` = the proxy's `MilkCooldown` as the
//! prefixes left it; Cow.MilkedAmount and BaseOven.get_CanRunWithNoFuel (queries) none;
//! GrowableEntity's RPCs (gates on the plant, `*All` calls) `other` = the RPC's player.

use bevy_ecs::prelude::*;
use rsf_plugins::{Route, Site, patched};

use super::route::{call_mut, entity, gate};
use crate::entity::Networkable;
use crate::farming::rpc::{Act, run_unrouted};

fn player_id(world: &World, site: Site, player: Entity) -> Option<u64> {
    world.get::<Networkable>(player).filter(|_| patched(site)).map(|n| n.id.0)
}

/// BaseMountable.MountPlayer around `body`.
pub fn mount_player(world: &mut World, seat: Entity, player: Entity, body: impl FnOnce(&mut World)) {
    let Some(other) = player_id(world, Site::BaseMountableMountPlayer, player) else { return body(world) };
    gate(world, Site::BaseMountableMountPlayer, Some(seat), Route { other, ..Route::default() }, |w, _| body(w));
}

/// BaseOven.SVSwitch around `body` (the RPC's bit is the caller's: prefixes see it in `msg.read`).
pub fn sv_switch(world: &mut World, oven: Entity, player: Entity, on: bool, body: impl FnOnce(&mut World)) {
    let Some(other) = player_id(world, Site::BaseOvenSVSwitch, player) else { return body(world) };
    gate(world, Site::BaseOvenSVSwitch, Some(oven), Route { other, i: [on.into(), 0], ..Route::default() }, |w, _| body(w));
}

/// Cow.TryMilk around `body`, which gets the cooldown (`cooldown` unpatched); false = a prefix
/// skipped it.
pub fn try_milk(world: &mut World, cow: Entity, player: Entity, cooldown: f32, body: impl FnOnce(&mut World, f32)) -> bool {
    let Some(other) = player_id(world, Site::CowTryMilk, player) else {
        body(world, cooldown);
        return true;
    };
    gate(world, Site::CowTryMilk, Some(cow), Route { other, f: [cooldown, 0.0], ..Route::default() }, |w, r| body(w, r.f[0]))
}

/// GrowableEntity.RPC_PickFruit / RPC_TakeClone / RPC_RemoveDying around `body` (EatFruit and
/// the `*All` RPCs unrouted).
pub fn growable(world: &mut World, g: Entity, player: Entity, act: Act, body: impl FnOnce(&mut World)) {
    let site = match act {
        Act::PickFruit => Site::GrowableEntityPickFruit,
        Act::TakeClone => Site::GrowableEntityTakeClone,
        Act::RemoveDying => Site::GrowableEntityRemoveDying,
        Act::EatFruit => return body(world),
    };
    let Some(other) = player_id(world, site, player) else { return body(world) };
    gate(world, site, Some(g), Route { other, ..Route::default() }, |w, _| body(w));
}

/// A query on `e`'s proxy: the patched method's answer, None unpatched or unrouted.
fn query(world: &mut World, site: Site, e: Entity) -> Option<f64> {
    patched(site).then(|| call_mut(world, site, Some(e), &mut Route::default())).flatten()
}

/// Cow.MilkedAmount, `native` unless patched.
pub fn milked_amount(world: &mut World, cow: Entity, native: i32) -> i32 {
    query(world, Site::CowMilkedAmount, cow).map_or(native, |r| r as i32) // as-ok: a plugin's int
}

/// BaseOven.get_CanRunWithNoFuel (BaseOven's own, not an override), `native` unless patched.
pub fn can_run_with_no_fuel(world: &mut World, oven: Entity, native: bool) -> bool {
    query(world, Site::BaseOvenCanRunWithNoFuel, oven).map_or(native, |r| r != 0.0)
}

/// `route::original` for these sites: a plugin's own call, or a query's body.
pub(super) fn original(world: &mut World, site: Site, e: Option<Entity>, call: &Route) -> f64 {
    let Some(e) = e else { return 0.0 };
    match site {
        Site::CowMilkedAmount => return crate::livestock::milk::milked_amount_unrouted(world, e).unwrap_or(0).into(),
        Site::BaseOvenCanRunWithNoFuel => {
            return f64::from(u8::from(crate::base::oven_model::can_run_with_no_fuel_unrouted(world, e).unwrap_or(false)));
        }
        _ => {}
    }
    let Some(player) = entity(world, call.other) else { return 0.0 };
    match site {
        // Vanilla returns when the seat is taken.
        Site::BaseMountableMountPlayer if crate::vehicle::mount::mounted_on(world, e).is_none() => {
            let anchor = crate::vehicle::mount::anchor_position(world, e).into();
            crate::vehicle::mount::mount_player_unrouted(world, player, e, anchor);
        }
        Site::BaseOvenSVSwitch if world.get::<crate::base::oven::Oven>(e).is_some() => {
            crate::base::oven::sv_switch_unrouted(world, player, e, call.i[0] != 0);
        }
        Site::CowTryMilk => return f64::from(u8::from(crate::livestock::milk::try_milk_with(world, player, e, Some(call.f[0])))),
        Site::GrowableEntityPickFruit => run_unrouted(world, e, player, Act::PickFruit, false),
        Site::GrowableEntityTakeClone => run_unrouted(world, e, player, Act::TakeClone, false),
        Site::GrowableEntityRemoveDying => run_unrouted(world, e, player, Act::RemoveDying, false),
        Site::GrowableEntityPickFruitAll => run_unrouted(world, e, player, Act::PickFruit, true),
        Site::GrowableEntityTakeCloneAll => run_unrouted(world, e, player, Act::TakeClone, true),
        Site::GrowableEntityRemoveDyingAll => run_unrouted(world, e, player, Act::RemoveDying, true),
        _ => {}
    }
    0.0
}

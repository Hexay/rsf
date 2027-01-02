//! `BasePlayer.Teleport`: the server moves the player, tells its group and then the player itself.

use bevy_ecs::prelude::*;
use rsf_antihack::ForceRpc;

use super::PositionDirty;
use super::antihack::{AntiHack, force, place};
use super::network::try_schedule_group_update;
use crate::sim::SimTime;

/// port: BasePlayer.Teleport(Vector3) — `MovePosition` (AntiHack tick path restarts in the parent's
/// space; `NetworkPositionTick`'s send; `ForceUpdateTriggers`: parenting, hurt), `ForcePositionTo`;
/// Harmony first (`plugins::route`).
#[crate::probe::hit]
pub fn teleport(world: &mut World, e: Entity, to: crate::math::Vec3) {
    if !crate::plugins::route::teleport(world, e, to) {
        teleport_unrouted(world, e, to);
    }
}

/// [`teleport`] without Harmony routing (a patched Teleport's original; plugin position writes).
pub fn teleport_unrouted(world: &mut World, e: Entity, to: crate::math::Vec3) {
    let _probe = crate::probe::call(world, "BasePlayer.Teleport", |w| crate::probe::Site {
        ent: crate::probe::ent(w, e),
        user: crate::probe::user(w, e),
        v: vec![("position", to.into())],
    });
    let now = world.resource::<SimTime>().seconds();
    let local = crate::parent::of(world, e).map(|p| crate::parent::to_local(world, p.entity, to.into()));
    if let Some(mut ah) = world.get_mut::<AntiHack>(e) {
        ah.state.teleport(local.unwrap_or(to.into()));
    }
    // Gotcha: a parented Transform keeps `localPosition` only, so its `position` reads back an ulp or more off `to`
    let at = local.and_then(|l| crate::parent::set_local(world, e, l)).unwrap_or(to.into());
    place(world, e, at);
    super::player_grid::move_player(world, e);
    if !super::valid_bounds::test(world, e) {
        // TODO(exact): `OnInvalidPosition` kills here; ours at the next broadcast.
        world.entity_mut(e).insert(PositionDirty);
    } else if super::position_tick::tick(world, e) {
        try_schedule_group_update(&mut world.entity_mut(e), now);
        super::network::send_network_update_position(world, e);
    }
    super::force_triggers::force_update_triggers(world, e, true, true, true);
    force(world, e, ForceRpc::PositionTo, to.into());
}

//! Keeping riders on their mount anchors (`super::mount` re-exports these).

use bevy_ecs::prelude::*;

use super::mount::{Mounted, Rider, parent_seat, place};
use crate::entity::Transform;
use crate::math::Vec3;

fn riders(world: &mut World) -> Vec<(Entity, Mounted)> {
    crate::entity::net_cached::with_query::<(Entity, &Mounted), (), _>(world, |q, w| q.iter(w).map(|(e, m)| (e, *m)).collect())
}

/// Per frame, late: a rider moved since [`player_sync_cycle`] (an admin teleport, a vehicle moved
/// in Update) is put back on its anchor; a rider that died or whose seat is gone is dismounted in
/// place (`DismountPlayer(lite)`).
pub fn sync(world: &mut World) {
    let riders = riders(world);
    for (player, m) in riders {
        let alive = !crate::combat::state::is_dead(world, player);
        let seat_ok = world.get::<Rider>(m.seat).is_some_and(|r| r.0 == player);
        if !alive || !seat_ok {
            super::dismount::leave_in_place(world, player, m, seat_ok);
            continue;
        }
        reposition(world, player, &m, false);
    }
}

/// port: BaseMountable.PlayerSyncCycle — in ServerMgr.Update: after the fixed steps, before invokes.
#[crate::probe::hit]
pub fn player_sync_cycle(world: &mut World) {
    let riders = riders(world);
    for (player, m) in riders {
        let seat_ok = world.get::<Rider>(m.seat).is_some_and(|r| r.0 == player);
        if seat_ok && !crate::combat::state::is_dead(world, player) {
            reposition(world, player, &m, true);
        }
    }
}

/// port: BaseMountable.MountedPlayerSync (`RepositionPerFrame`) — `MovePosition` every frame, so
/// an unchanged anchor still runs the position tick's tail; `sync`'s late pass only on a change.
/// A `Parent` seat's rider follows its seat unsent (vanilla's child transform).
#[crate::probe::hit]
fn reposition(world: &mut World, player: Entity, m: &Mounted, every_frame: bool) {
    let anchor = super::ballista::pose::anchor_position(world, m.seat).map_or_else(|| m.anchor(world), Vec3::from);
    let at = super::mount::rider_pose::seated_position(world, player, anchor);
    let sent = parent_seat(world, player).is_none();
    if (every_frame && sent) || world.get::<Transform>(player).is_some_and(|t| t.position != at) {
        place(world, player, at, sent);
    }
}

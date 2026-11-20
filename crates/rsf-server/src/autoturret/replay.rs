//! Replays: a player turret's brain beside vanilla's recorded ticks (`clocks::turret`). The tap
//! records `IdleTick` only, so ours runs `OfflineTick` (aim up) every frame while offline,
//! `ServerDo` every frame, and `TargetTick` on the 0.2 s `RunScheduledTick` grid phased from the
//! last recorded tick; `TargetScan` runs from the scan list as live. The clocks' `Turret` (save,
//! `SendAimDir`) follows the brain's aim. See docs/server/TURRETS.md § Player turrets: brain.

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;

use super::{Brain, aim, realtime, scan, schedule, tick, with_brain};
use crate::clocks::pins::Turret;
use crate::entity::Networkable;

const TICK: f32 = 0.2;

fn player_brain(world: &World, e: Entity) -> bool {
    world.get::<Brain>(e).is_some_and(|b| b.player)
}

/// A recorded `RunScheduledTick` at `at`: `TargetTick` when ours has a target (true), else the
/// caller runs the recorded `IdleTick` and hands its aim to [`idled`].
pub fn scheduled_tick(world: &mut World, e: Entity, at: f32) -> bool {
    if !player_brain(world, e) {
        return false;
    }
    with_brain(world, e, |w, b| {
        b.replay_next_tick = at + TICK;
        b.last_tick_time = at;
        let targeting = scan::has_target(w, b);
        if targeting {
            tick::target_tick(w, e, b);
        }
        targeting
    })
    .unwrap_or(false)
}

/// The recorded `IdleTick`'s aim becomes the brain's.
pub fn idled(world: &mut World, e: Entity, st: &Turret) {
    if let Some(mut b) = world.get_mut::<Brain>(e).filter(|b| b.player) {
        b.aim_dir = st.aim;
    }
}

/// A recorded `SendAimDir`: the brain's aim and whether it targets; `None`: no player brain.
pub fn send_state(world: &World, e: Entity, st: &mut Turret) -> Option<bool> {
    let b = world.get::<Brain>(e).filter(|b| b.player)?;
    st.aim = b.aim_dir;
    Some(scan::has_target(world, b))
}

/// Every frame, each player turret on the scan list (spawn order): `OfflineTick`, `ServerDo`,
/// the unrecorded target ticks; then the clocks' aim follows.
pub fn frame(world: &mut World, turrets: &mut HashMap<u64, Turret>, now: f32) {
    for e in schedule::scan_list(world) {
        if !player_brain(world, e) {
            continue;
        }
        let rt = realtime(world);
        let online = scan::is_online(world, e);
        let aim_dir = with_brain(world, e, |w, b| {
            if !online {
                b.aim_dir = Vec3::UP;
            }
            let dt = (rt - b.last_server_tick) as f32;
            b.last_server_tick = rt;
            aim::update_facing_to_target(w, e, b, dt);
            if online && scan::has_target(w, b) && b.replay_next_tick > 0.0 && b.replay_next_tick <= now {
                b.replay_next_tick += TICK;
                b.last_tick_time = now;
                tick::target_tick(w, e, b);
            }
            b.aim_dir
        });
        let id = world.get::<Networkable>(e).map(|n| n.id.0);
        if let (Some(aim), Some(st)) = (aim_dir, id.and_then(|id| turrets.get_mut(&id))) {
            st.aim = aim;
        }
    }
}

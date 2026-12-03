//! TriggerMount's `CheckForMount` invoke on a [`super::hurt_ex::Slot`]: a player standing 3.5 s
//! (moved < 0.5 m) in a car module's mount trigger is put in its ideal seat.

use bevy_ecs::prelude::*;

use super::hurt::HurtState;
use super::hurt_ex::{MOUNT_CHECK_DELAY, slot_mut};
use super::hurt_ex_fields::Kind;
use crate::entity::Networkable;
use crate::entity::player_flags::{is_admin, is_developer, is_sleeping};

const MOUNT_DELAY: f32 = 3.5;
const MAX_MOVE: f32 = 0.5;

/// port: TriggerMount.CheckForMount — `GetComponentInParent<BaseVehicle>` is the host (a module is
/// a BaseVehicle).
#[crate::probe::hit]
fn check_for_mount(world: &mut World, host: Entity, i: usize, now: f32) {
    let Some(list) = slot_mut(world, host, i).filter(|s| !s.contents.is_empty()).map(|s| s.entry.iter().collect::<Vec<_>>()) else { return };
    for (e, (entry_time, entry_pos)) in list {
        if !crate::entity::is_valid(world, Some(e)) {
            continue;
        }
        let admin_flying = (is_admin(world, e) || is_developer(world, e)) && crate::entity::standing::is_flying(world, e);
        if crate::combat::state::is_dead(world, e) || admin_flying {
            continue;
        }
        let pos = crate::entity::bounds::position(world, e).unwrap_or_default();
        let still = crate::math::unity::magnitude(pos - entry_pos) < MAX_MOVE;
        let due = world.get::<super::Mounted>(e).is_none() && !is_sleeping(world, e) && entry_time + MOUNT_DELAY < now && still;
        if due && !crate::combat::state::is_dead(world, host) {
            // RPC-shaped refusals only log; CheckForMount ignores the outcome.
            let _ = super::mount::vehicle_attempt_mount(world, e, host);
        } else if let Some(mut s) = slot_mut(world, host, i) {
            s.entry.set(e, (now, pos));
            s.process_at = Some(now + MOUNT_CHECK_DELAY);
        }
    }
}

/// The `CheckForMount` invokes due this frame; runs after `hurt_ex_tick::ticks`.
pub fn ticks(world: &mut World) {
    if crate::clocks::grid::between_frames(world) {
        return;
    }
    let now = crate::determinism::start::time(world);
    let mut busy: Vec<(u64, Entity)> = world
        .query::<(Entity, &Networkable, &HurtState)>()
        .iter(world)
        .filter(|(_, _, s)| s.1.iter().any(|x| x.kind == Kind::Mount && x.process_at.is_some_and(|t| t <= now)))
        .map(|(e, n, _)| (n.id.0, e))
        .collect();
    busy.sort_unstable();
    for (_, host) in busy {
        let count = world.get::<HurtState>(host).map_or(0, |s| s.1.len());
        for i in 0..count {
            let due = slot_mut(world, host, i).is_some_and(|s| s.kind == Kind::Mount && s.process_at.is_some_and(|t| t <= now));
            if !due {
                continue;
            }
            if let Some(mut s) = slot_mut(world, host, i) {
                s.process_at = None;
            }
            check_for_mount(world, host, i, now);
        }
    }
}

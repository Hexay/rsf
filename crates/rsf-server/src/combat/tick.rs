//! The damage model's timed calls, every frame (Inbound): due `WoundingTick` invokes, then the
//! pinned NPC hits and shots now due.

use bevy_ecs::prelude::*;

use super::state::CombatState;
use crate::entity::Networkable;
use crate::entity::net_cached::with_query;
use crate::sim::SimTime;

/// Runs each player's due `WoundingTick`, in net id order, then `npc_hits::frame`, `npc::shots::frame`.
pub fn combat_tick(world: &mut World) {
    let now = world.resource::<SimTime>().seconds();
    let mut due: Vec<(u64, Entity)> = with_query::<(Entity, &Networkable, &CombatState), (), _>(world, |q, world| {
        q.iter(world)
            .filter(|(_, _, s)| s.wounding.next_tick.is_some_and(|t| t <= now))
            .map(|(e, n, _)| (n.id.0, e))
            .collect()
    });
    due.sort_unstable();
    for (_, e) in due {
        super::wounded::wounding_tick(world, e);
    }
    super::npc_hits::frame(world);
    crate::npc::shots::frame(world);
}

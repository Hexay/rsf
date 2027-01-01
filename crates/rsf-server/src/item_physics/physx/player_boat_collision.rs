//! `PlayerBoat.ProcessCollision`: a heavy, fast player boat breaks the floating junk pile it runs into.

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use rsf_net::DestroyMode;
use rsf_physx::reports::{Actor, Report};

use super::{PhysxBody, Scene, entity_actors, player_boat};
use crate::conn::convars;
use crate::deployable::ctx;

/// port: PlayerBoat.OnCollisionEnter — for each touch a player boat's body reports.
/// port: PlayerBoat.ProcessCollision
#[crate::probe::hit]
pub(super) fn on_reports(world: &mut World, reports: &[Report]) {
    if reports.is_empty() {
        return;
    }
    let boats: HashMap<u32, Entity> = world
        .query::<(Entity, &PhysxBody)>()
        .iter(world)
        .filter_map(|(e, b)| match *b {
            PhysxBody::Live { id, .. } => Some((id, e)),
            _ => None,
        })
        .filter(|&(_, e)| player_boat::is(world, e))
        .collect();
    for r in reports {
        for (me, them) in [(r.a, r.b), (r.b, r.a)] {
            let Actor::Dynamic(id) = me.0 else { continue };
            let Some(&boat) = boats.get(&id) else { continue };
            let Some(s) = world.get_non_send::<Scene>() else { return };
            let Some((hit, _)) = entity_actors::owner(&s.cells, them.0, them.1) else { continue };
            // gotcha: as in OnCollisionEnter, the hit has already slowed the boat
            let speed = rsf_unity::arr::magnitude(s.world.state(id).v);
            if !ctx::is(world, hit, "JunkPileWater") {
                continue;
            }
            let broken = breaks_junk_pile(world, boat, hit, speed);
            tracing::debug!("boat {} at {speed} m/s, junk pile {} broken {broken}", ctx::net_id(world, boat), ctx::net_id(world, hit));
            if broken {
                crate::entity::kill::kill_mode(world, hit, DestroyMode::GIB);
            }
        }
    }
}

/// port: JunkPileWater.ShouldBeDestroyedBy
/// port: JunkPileWater.ShouldJunkpileBeDestroyedBy
/// port: GhostShip.ShouldJunkpileBeDestroyedBy — never.
#[crate::probe::hit]
fn breaks_junk_pile(world: &World, boat: Entity, pile: Entity, speed: f32) -> bool {
    !ctx::is(world, pile, "GhostShip")
        && convars::flag(world, "junkpilewater.destroyablebyplayerboats", true)
        && player_boat::mass(world, boat).is_some_and(|m| m >= convars::float(world, "junkpilewater.minimumplayerboatmasstobedestroyed", 2000.0))
        && speed >= convars::float(world, "junkpilewater.minimumplayerboatvelocitytobedestroyed", 5.0)
}

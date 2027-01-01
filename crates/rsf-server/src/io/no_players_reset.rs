//! `NoPlayersIOReset`: a caboose's two light switches go off once no player is near it (NoPlayersIOReset.cs). The component
//! sits on the `ServerOnly` object of both caboose prefabs, which has the root's own pose.

use bevy_ecs::prelude::*;

use super::{node_id, with_io};
use crate::deployable::ctx;
use crate::entity::Transform;
use crate::entity::invoke_handler::invoke_randomized;
use crate::truth::Prefabs;

pub const CHECK: &str = "NoPlayersIOReset.Check";
/// The component's GameObject below its entity.
pub const OBJECT: &str = "ServerOnly";

const CARRIERS: [&str; 2] = [
    "assets/content/vehicles/trains/caboose/traincaboose.entity.prefab",
    "assets/content/vehicles/trains/caboose/traincaboose.static.prefab",
];
/// `radius` and `timeBetweenChecks` of both (truth spawngroups.json `noPlayersResets`).
const RADIUS: f32 = 50.0;
const TIME_BETWEEN_CHECKS: f32 = 180.0;

/// `CHECK`'s initial, repeat and random on a carrier.
pub fn timing(world: &World, prefab: u32) -> Option<(f32, f32, f32)> {
    let info = world.resource::<Prefabs>().get(prefab)?;
    let jitter = (f64::from(TIME_BETWEEN_CHECKS) * f64::from(0.1f32)) as f32;
    CARRIERS.iter().any(|c| info.path.eq_ignore_ascii_case(c)).then_some((TIME_BETWEEN_CHECKS, TIME_BETWEEN_CHECKS, jitter))
}

/// port: NoPlayersIOReset.OnEnable — before its entity's Spawn; a loaded one's is `determinism::start_list`'s row.
#[crate::probe::hit]
pub fn on_enable(world: &mut World, e: Entity, prefab: u32) {
    if let Some((initial, repeat, random)) = timing(world, prefab) {
        invoke_randomized(world, e, CHECK, initial, repeat, random);
    }
}

/// port: NoPlayersIOReset.Check
#[crate::probe::hit]
pub fn check(world: &mut World, e: Entity) {
    let Some(at) = world.get::<Transform>(e).map(|t| t.position) else { return };
    if !crate::spawn_group::puzzle_tick::any_players_within(world, at, RADIUS, 0.0, false, false) {
        reset(world, e);
    }
}

/// port: NoPlayersIOReset.Reset — `entitiesToReset` are the carrier's light switches, in child order.
#[crate::probe::hit]
fn reset(world: &mut World, e: Entity) {
    let children = crate::children::parented_children(world, e);
    let switches: Vec<u64> = children.into_iter().filter(|&c| ctx::is(world, c, "ElectricSwitch")).filter_map(|s| node_id(world, s)).collect();
    with_io(world, |io| {
        for id in switches {
            if io.nodes.contains_key(&id) {
                rsf_io::virt::reset_io_state(io, id);
                rsf_io::base::mark_dirty(io, id);
            }
        }
    });
}

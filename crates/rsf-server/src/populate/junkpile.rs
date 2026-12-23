//! `JunkPile.SinkAndDestroy`: the pile's spawn groups are cleared, it is flagged `Reserved8`,
//! told to `CLIENT_StartSink`, dropped 5 m and killed 22 s later (the kill moves it to the sunk
//! position's cell first: `entity::kill`). Its trigger, `TimeOut`
//! (1800 ± 30 s after `ServerInit`, re-tried every 30 s while a player is within 15 m) or
//! `CheckEmpty`, is not run here: a replay pins when vanilla's pile sank (`gather::pins`).
// TODO: JunkPile.StartTimeout / CheckEmpty / KillIfOnSleepingBag for unpinned runs.

use bevy_ecs::prelude::*;

use crate::base::flags::{self, BaseFlags, RESERVED8};
use crate::building::Placed;
use crate::entity::rpc::rpc_to_group;
use crate::entity::saved::Restored;
use crate::entity::{NetworkDirty, Transform, kill};
use crate::truth::StringPool;

pub const SINK_DEPTH: f32 = 5.0;
const KILL_DELAY: f32 = 22.0;

/// Piles sinking, with when `KillMe` runs.
#[derive(Resource, Debug, Default)]
pub struct Sinking(Vec<(f32, Entity)>);

/// port: JunkPile.SinkAndDestroy — `group` is what its spawn groups hold (`SpawnGroup.Clear`).
#[crate::probe::hit]
pub fn sink_and_destroy(world: &mut World, pile: Entity, group: &[Entity]) {
    for &e in group {
        if world.get_entity(e).is_ok() {
            kill::kill(world, e);
        }
    }
    if world.get::<Placed>(pile).is_none()
        && world.get::<BaseFlags>(pile).is_none()
        && world.get::<Restored>(pile).is_none()
    {
        world.entity_mut(pile).insert(BaseFlags::default());
    }
    flags::set(world, pile, RESERVED8, true);
    world.entity_mut(pile).insert(NetworkDirty);
    let name = world.resource::<StringPool>().get("CLIENT_StartSink");
    rpc_to_group(world, pile, name, Vec::new());
    if let Some(mut tf) = world.get_mut::<Transform>(pile) {
        tf.position.y -= SINK_DEPTH;
    }
    crate::entity::colliders::move_colliders(world, pile);
    let at = world.resource::<crate::sim::SimTime>().seconds() + KILL_DELAY;
    world.get_resource_or_insert_with(Sinking::default).0.push((at, pile));
}

/// `KillMe` of the piles whose 22 s are up.
pub fn tick(world: &mut World, now: f32) {
    let Some(mut s) = world.get_resource_mut::<Sinking>() else { return };
    if s.0.is_empty() {
        return;
    }
    let due: Vec<Entity> = s.0.iter().filter(|(t, _)| *t <= now).map(|&(_, e)| e).collect();
    s.0.retain(|(t, _)| *t > now);
    for e in due {
        if world.get_entity(e).is_ok() {
            kill_me(world, e);
        }
    }
}

/// port: JunkPile.KillMe
#[crate::probe::hit]
fn kill_me(world: &mut World, pile: Entity) {
    kill::kill(world, pile);
}

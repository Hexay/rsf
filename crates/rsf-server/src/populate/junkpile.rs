//! `JunkPile.SinkAndDestroy`: the pile's spawn groups are cleared, it is flagged `Reserved8`,
//! told to `CLIENT_StartSink`, dropped 5 m and killed 22 s later (the kill moves it to the sunk
//! position's cell first: `entity::kill`). Its trigger is `spawn_group::junk_sink` on a live server; a
//! replay pins when vanilla's pile sank (`gather::pins`).

use bevy_ecs::prelude::*;

use crate::base::flags::{self, BaseFlags, RESERVED8};
use crate::building::Placed;
use crate::entity::invoke_handler::{InvokeHandler, invoke_randomized};
use crate::entity::rpc::rpc_to_group;
use crate::entity::saved::Restored;
use crate::entity::{NetworkDirty, Transform, kill};
use crate::truth::StringPool;

pub const SINK_DEPTH: f32 = 5.0;
const KILL_DELAY: f32 = 22.0;

pub const KILL_ME: &str = "JunkPile.KillMe";

/// Piles sinking without an `InvokeHandler`, with when `KillMe` runs.
#[derive(Resource, Debug, Default)]
pub struct Sinking(Vec<(f32, Entity)>);

/// port: JunkPile.SinkAndDestroy — `clear_groups` and `clear_npc`: `SpawnGroup.Clear` of
/// `spawngroups` and of `NPCSpawn`.
#[crate::probe::hit]
pub fn sink_and_destroy(world: &mut World, pile: Entity, clear_groups: impl FnOnce(&mut World), clear_npc: impl FnOnce(&mut World)) {
    clear_groups(world);
    if world.get::<Placed>(pile).is_none()
        && world.get::<BaseFlags>(pile).is_none()
        && world.get::<Restored>(pile).is_none()
    {
        world.entity_mut(pile).insert(BaseFlags::default());
    }
    flags::set(world, pile, RESERVED8, true);
    world.entity_mut(pile).insert(NetworkDirty);
    clear_npc(world);
    let name = world.resource::<StringPool>().get("CLIENT_StartSink");
    rpc_to_group(world, pile, name, Vec::new());
    if let Some(mut tf) = world.get_mut::<Transform>(pile) {
        tf.position.y -= SINK_DEPTH;
    }
    crate::entity::colliders::move_colliders(world, pile);
    if world.contains_resource::<InvokeHandler>() {
        return invoke_randomized(world, pile, KILL_ME, KILL_DELAY, -1.0, 0.0);
    }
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
pub fn kill_me(world: &mut World, pile: Entity) {
    kill::kill(world, pile);
}

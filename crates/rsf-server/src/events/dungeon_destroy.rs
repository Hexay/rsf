//! Dungeon kills chain through saved refs: an entry portal takes its dungeon, a dungeon its exit portal.
//! Only restored records carry the refs here; a dungeon made this session has none yet.

use bevy_ecs::prelude::*;

use crate::entity::saved::Restored;
use crate::entity::{NetId, NetIndex, Networkable, kill};
use crate::truth::Prefabs;

fn is(world: &World, e: Entity, t: &str) -> bool {
    world.get::<Networkable>(e).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id)).is_some_and(|p| p.is(t))
}

fn by_uid(world: &World, uid: u64) -> Option<Entity> {
    (uid != 0).then(|| world.resource::<NetIndex>().0.get(&NetId(uid)).copied()).flatten()
}

/// port: ProceduralDynamicDungeon.DoServerDestroy — before base: `exitPortal.Kill()`.
/// TODO(exact): `KillPlayers` first; a boot EnforceLimits has no players inside.
#[crate::probe::hit]
pub fn before_base(world: &mut World, e: Entity) {
    if !is(world, e, "ProceduralDynamicDungeon") {
        return;
    }
    let uid = world.get::<Restored>(e).and_then(|r| r.0.procedural_dungeon.as_ref()).map_or(0, |d| d.exit_portal_id.0);
    if let Some(exit) = by_uid(world, uid) {
        kill::kill(world, exit);
    }
}

/// port: HalloweenDungeon.DoServerDestroy — after base: `dungeonInstance.Kill()`.
/// TODO(exact): a dungeon made this session (`HalloweenDungeonState.dungeon_uid` isn't held on the entity).
#[crate::probe::hit]
pub fn after_base(world: &mut World, e: Entity) {
    if !is(world, e, "HalloweenDungeon") {
        return;
    }
    let uid = world.get::<Restored>(e).and_then(|r| r.0.io_entity.as_ref()).map_or(0, |io| io.generic_ent_ref3.0);
    if let Some(dungeon) = by_uid(world, uid) {
        // its saved children (the barrels) die with it, as with any boot kill (populate::enforce_limits)
        crate::children::link_restored_under(world, dungeon);
        kill::kill(world, dungeon);
    }
}

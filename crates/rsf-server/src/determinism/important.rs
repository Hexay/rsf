//! `ServerMgr.CreateImportantEntities`: the server's singleton entities, after InitialSpawn on a
//! fresh world (a loaded save has them).

use bevy_ecs::prelude::*;

use crate::entity::Networkable;
use crate::math::Vec3;
use crate::truth::Prefabs;

/// `DeepSeaManager.DeepSeaBounds.center`.
const DEEP_SEA_CENTER: Vec3 = Vec3::new(-5900.0, 0.0, 0.0);

/// port: ServerMgr.CreateImportantEntities — in vanilla's order. `clan.enabled` is on by default
/// (vanilla's fresh boot has clan_manager).
#[crate::probe::hit]
pub fn create_important_entities(world: &mut World) {
    let zero = Vec3::new(0.0, 0.0, 0.0);
    create_important(world, "EnvSync", "assets/bundled/prefabs/system/net_env.prefab", zero);
    create_important(world, "CommunityEntity", "assets/bundled/prefabs/system/server/community.prefab", zero);
    create_important(world, "ResourceDepositManager", "assets/bundled/prefabs/system/server/resourcedepositmanager.prefab", zero);
    create_important(world, "RelationshipManager", "assets/bundled/prefabs/system/server/relationship_manager.prefab", zero);
    create_important(world, "ClanManager", "assets/bundled/prefabs/system/server/clan_manager.prefab", zero);
    create_important(world, "TreeManager", "assets/bundled/prefabs/system/tree_manager.prefab", zero);
    crate::entity::global::create_if_missing(world);
    create_important(world, "CopyPasteEntity", "assets/bundled/prefabs/system/copy_paste.prefab", zero);
    create_important(world, "BuriedItems", "assets/bundled/prefabs/system/server/buried_items.prefab", zero);
    crate::io::grid_spawn::create_for_fresh_world(world);
    create_deep_sea(world);
}

/// `CreateImportantEntities` on a loaded world: the CommunityEntity a save written without plugins lacks.
/// TODO(exact): the others too, once a loaded world's `PowergridManager` spawns no access points.
pub fn create_missing_on_load(world: &mut World) {
    create_important(world, "CommunityEntity", "assets/bundled/prefabs/system/server/community.prefab", Vec3::new(0.0, 0.0, 0.0));
}

/// port: ServerMgr.CreateDeepSea — the manager (its ServerInit spawns the entrance portals).
/// TODO: `Physics.SetBounds` per `DeepSea.enabled`.
#[crate::probe::hit]
fn create_deep_sea(world: &mut World) {
    create_important(world, "DeepSeaManager", "assets/bundled/prefabs/system/deep_sea_manager.prefab", DEEP_SEA_CENTER);
}

/// port: ServerMgr.CreateImportantEntity — `path` created and spawned unless an entity of `type_name`
/// exists; whether it was.
#[crate::probe::hit]
fn create_important(world: &mut World, type_name: &str, path: &str, position: Vec3) -> bool {
    let prefabs = world.resource::<Prefabs>();
    let Some(prefab) = prefabs.id_of(path) else { return false };
    let ids: Vec<u32> = world.query::<&Networkable>().iter(world).map(|n| n.prefab_id).collect();
    let prefabs = world.resource::<Prefabs>();
    if ids.iter().any(|&p| prefabs.get(p).is_some_and(|i| i.is(type_name))) {
        return false;
    }
    crate::entity::spawn::create_entity(world, prefab, position, Vec3::new(0.0, 0.0, 0.0)).is_some()
}

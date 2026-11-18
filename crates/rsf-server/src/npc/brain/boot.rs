//! `rsf.navmesh.boot`: the default navmesh vanilla held when its boot spawned the start list (the
//! map's cache, before the boot rebuilds), while ours starts on the det start save's. The start
//! list's spawn samples and OnEnable syncs read it; it drops after the first brain frame
//! (AI.md § Boot navmesh).

use bevy_ecs::entity::Entity;
use bevy_ecs::world::World;
use rsf_nav::NavMesh;

use super::NpcAi;
use crate::animal::brain::Excl;

pub(super) fn load(ai: &crate::animal::brain::AiConvars) -> Option<Excl<NavMesh>> {
    let (lib, mesh) = (ai.rustnative.as_ref()?, ai.navmesh_boot.as_ref()?);
    NavMesh::load(lib, mesh, 1).map_err(|e| tracing::warn!("rsf.navmesh.boot: {e}")).ok().map(Excl::new)
}

/// port: SpawnGroup.DoesRequireNavmeshToSpawn
/// For the brain classes (Gen1 NPCs); `BaseNPC2` owners are the caller's.
#[crate::probe::hit]
pub fn requires_navmesh_to_spawn(world: &World, prefab: u32) -> bool {
    let Some(ai) = world.get_resource::<NpcAi>() else { return false };
    ai.data.classes.get(&prefab).is_some_and(|c| c.prefab.agent.is_some() && c.prefab.navigator.can_use_navmesh)
}

/// The agent's `OnEnable` sync against the boot navmesh, when one is held: the body moves to that
/// bind and `agent` (bound on the live mesh, unsynced as after `RebindAgentsAfterNavmeshSwap`)
/// takes the body's position. False without a boot navmesh.
pub(super) fn sync_spawn_pose(world: &mut World, e: Entity, ai: &mut NpcAi, prefab: &rsf_npc::prefab::NpcPrefab, home: rsf_ai::math::V3, q: rsf_ai::agent::burst::Quat, agent: &mut Option<rsf_ai::agent::Agent>) -> bool {
    let Some(boot) = ai.boot.as_mut() else { return false };
    let at_boot = super::agent::new_agent(boot.get_mut(), None, prefab, home, q);
    super::agent::sync_spawn_pose(world, e, at_boot.as_ref());
    if let (Some(a), Some(b)) = (agent.as_mut(), at_boot.as_ref()) {
        a.position = b.position;
    }
    true
}

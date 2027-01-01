//! The brain calls event entities make on their NPCs (the Bradley's scientists:
//! `events::bradley::deploy`): `InitScientist`'s brain half, the recall, the `MountAPC` hand-back,
//! `LoadAIDesignAtIndex`. Without `rsf.npc.live` (no brain) each is a no-op that succeeds.

use std::sync::Arc;

use bevy_ecs::prelude::*;
use rsf_npc::design::{AiState, Design};

use super::dump::core_mut;
use super::{Kind, Live, NpcAi, NpcBrain, with_host};

/// The event entity that spawned the NPC (`VirtualInfoZone`'s owner, `MountAPC`'s fallback).
#[derive(Component, Debug, Clone, Copy)]
pub struct DeployedBy(pub Entity);

/// `f` on `e`'s brain and host, outside the brain frame; None without a brain.
fn with_brain<R>(world: &mut World, e: Entity, f: impl FnOnce(&mut Kind, &mut Live) -> R) -> Option<R> {
    let mut ai = world.remove_resource::<NpcAi>()?;
    let r = world.entity_mut(e).take::<NpcBrain>().and_then(|mut brain| {
        let r = with_host(world, e, &mut ai, &mut brain, f);
        world.entity_mut(e).insert(brain);
        r
    });
    world.insert_resource(ai);
    r
}

/// `RustNavMeshHelpers.SamplePosition(pos, out _, max, areaMask)` (Gen2 has no areas). No
/// navmesh loaded: true.
pub fn sample_navmesh(world: &mut World, pos: crate::math::Vec3, max: f32) -> bool {
    navmesh_hit(world, pos, max).is_some()
}

/// port: Rust.Ai.Gen2.RustNavMeshHelpers.SamplePosition
/// The hit's world position (a moving independent navmesh samples in its nav space). No navmesh
/// loaded: `pos` itself.
#[crate::probe::hit]
pub fn navmesh_hit(world: &mut World, pos: crate::math::Vec3, max: f32) -> Option<crate::math::Vec3> {
    use rsf_ai::agent::space;
    let npc_enable = crate::npc::npc_enable(world);
    let Some(mut ai) = world.get_resource_mut::<NpcAi>() else { return Some(pos) };
    let ai = ai.bypass_change_detection();
    let p = [pos.x, pos.y, pos.z];
    let hit = match crate::npc::navbuild::indnav::find_at(&mut ai.ind, p).filter(|m| npc_enable && m.is_built()) {
        Some(m) => {
            let s = m.space;
            let hit = m.nav.as_mut().and_then(|n| n.get_mut().sample_position(space::to_nav(s.as_ref(), p), [max; 3], false, false));
            hit.map(|(h, poly)| (space::to_world(s.as_ref(), h), poly))
        }
        None => match ai.nav.as_mut() {
            Some(n) => n.get_mut().sample_position(p, [max; 3], false, false),
            // npc_enable off and no global navmesh loaded (a det "none" run): vanilla has no navmesh to sample
            None if !npc_enable => None,
            None => return Some(pos),
        },
    };
    hit.map(|(h, _)| crate::math::Vec3::new(h[0], h[1], h[2]))
}

/// port: SpawnGroup.DoesRequireNavmeshToSpawn
/// For the brain classes (Gen1 NPCs: `BaseNavigator.CanUseNavMesh` on a nav agent); `BaseNPC2`
/// owners are the caller's.
#[crate::probe::hit]
pub fn requires_navmesh_to_spawn(world: &World, prefab: u32) -> bool {
    let Some(ai) = world.get_resource::<NpcAi>() else { return false };
    ai.data.classes.get(&prefab).is_some_and(|c| c.prefab.agent.is_some() && c.prefab.navigator.can_use_navmesh)
}

/// `SpawnScientist`'s brain setup: the spawner noted.
// TODO(NPC side): `VirtualInfoZone = AIRoot`'s zone posed on the hull, `MovementTickStartDelay = 0`,
// a road spawn's `Animal` agent type and `Walkable` area.
pub fn deployed_by(world: &mut World, e: Entity, by: Entity) {
    world.entity_mut(e).insert(DeployedBy(by));
}

/// port: BaseNavigator.PlaceOnNavMesh (`Brain.Navigator`)
#[crate::probe::hit]
pub fn place_on_navmesh(world: &mut World, e: Entity, y_offset: f32) -> bool {
    with_brain(world, e, |_, h| {
        let mut n = std::mem::take(&mut h.b.navigator);
        let ok = n.place_on_navmesh(h, y_offset);
        h.b.navigator = n;
        ok
    })
    .unwrap_or(true)
}

/// port: BradleyAPC.InitScientist (the brain half) — Entity[0] = the trigger player, known to its
/// senses (no threat stamp), Position[7] and [4] = here, Entity[7] = the APC; chase flags; Chase
/// (container 6) or TakeCover (4); `Think(0)`.
#[crate::probe::hit]
pub fn init_deployed(world: &mut World, e: Entity, apc: Entity, trigger: Entity, chase: bool) {
    let id = |w: &World, x: Entity| w.get::<crate::entity::Networkable>(x).map(|n| n.id.0);
    let (Some(player), Some(apc)) = (id(world, trigger), id(world, apc)) else { return };
    let long_range = super::arms::held(world, e).map(|w| can_use_at_long_range(world, w));
    let chase = chase || long_range == Some(false);
    with_brain(world, e, |kind, h| {
        let rt = h.rt();
        let here = h.me();
        let core = core_mut(kind);
        core.memory.entity.set(Some(player), 0, rt);
        let stamp = h.b.senses.last_threat_timestamp;
        let mut senses = std::mem::take(&mut h.b.senses);
        senses.set_known(player, h);
        senses.last_threat_timestamp = stamp;
        h.b.senses = senses;
        let core = core_mut(kind);
        core.memory.position.set(Some(here), 7, rt);
        core.memory.position.set(Some(here), 4, rt);
        core.memory.entity.set(Some(apc), 7, rt);
        let mut class = (*h.b.class).clone();
        class.prefab.nav.can_path_find_to_chase_target_if_no_move_point = chase;
        class.prefab.nav.can_use_random_move_point_if_non_found = !chase;
        h.b.class = Arc::new(class);
        let (s, c) = if chase { (AiState::Chase, 6) } else { (AiState::TakeCover, 4) };
        switch_and_think(kind, s, c, h);
    });
}

/// `AttackEntity.CanUseAtLongRange` of the held weapon's prefab.
fn can_use_at_long_range(world: &World, weapon: Entity) -> bool {
    let Some(id) = world.get::<crate::entity::Networkable>(weapon).map(|n| n.prefab_id) else { return true };
    let field = world.resource::<crate::truth::Prefabs>().get(id).and_then(|p| p.io.as_ref()?.get("CanUseAtLongRange").and_then(|v| v.as_bool()));
    field.unwrap_or(true)
}

/// port: BradleyAPC.RecallSpawnedScientists (per scientist) — `SwitchToState(MoveToVector3, 8)`,
/// `Think(0)`.
#[crate::probe::hit]
pub fn recall(world: &mut World, e: Entity) {
    with_brain(world, e, |kind, h| switch_and_think(kind, AiState::MoveToVector3, 8, h));
}

/// port: ScientistBrain+MountAPC.StateEnter — `Events.Memory.Entity[7]`'s `OnScientistMounted`,
/// then `Kill()` (deferred past the brain frame: the brain is out of the entity).
#[crate::probe::hit]
pub fn mount_apc(h: &mut Live, apc: Option<u64>) {
    let apc = apc.and_then(|id| h.w.resource::<crate::entity::NetIndex>().0.get(&crate::entity::NetId(id)).copied());
    if let Some(apc) = apc.filter(|&a| h.w.get::<crate::events::bradley::Bradley>(a).is_some()) {
        crate::events::bradley::scientists::on_scientist_mounted(h.w, apc, h.e);
    }
    kill(h.w, h.e);
}

/// The brain's own `BaseEntity.Kill()` (`KillSelf`, `MountAPC`, a next position out of bounds): gone with the brain
/// frame, without the corpse a death leaves.
pub fn kill(world: &mut World, e: Entity) {
    world.get_resource_or_init::<Killed>().0.push(e);
}

/// NPCs whose brain killed them this frame.
#[derive(Resource, Debug, Default)]
pub struct Killed(Vec<Entity>);

/// The brain frame's end: the brains' kills.
pub fn flush(world: &mut World) {
    let Some(list) = world.get_resource_mut::<Killed>().map(|mut m| std::mem::take(&mut m.0)) else { return };
    for e in list {
        if world.get_entity(e).is_ok() {
            crate::entity::kill::kill(world, e);
        }
    }
}

/// port: BaseAIBrain.LoadAIDesignAtIndex — `Designs[index]` from cfg/ai, then its default state.
#[crate::probe::hit]
pub fn load_ai_design_at_index(world: &mut World, e: Entity, index: usize) -> bool {
    let cfg = world.resource::<crate::config::ServerConfig>().ai.clone();
    let Some(dir) = cfg.npc_designs.clone().or_else(|| super::data::designs_dir(cfg.rustnative.as_deref())) else { return false };
    with_brain(world, e, |kind, h| {
        let Some(name) = h.b.class.prefab.designs.get(index) else { return false };
        let Ok(design) = std::fs::read(dir.join(name)).map_err(|e| e.to_string()).and_then(|b| Design::decode(&b)) else { return false };
        match kind {
            Kind::Scientist(b) => b.load_design(design, h),
            Kind::Scarecrow(b) => b.load_design(design, h),
        }
        true
    })
    .unwrap_or(false)
}

fn switch_and_think(kind: &mut Kind, s: AiState, container: i32, h: &mut Live) {
    match kind {
        Kind::Scientist(b) => {
            b.switch_to_state(s, container, h);
            b.think(0.0, h);
        }
        Kind::Scarecrow(b) => {
            b.switch_to_state(s, container, h);
            b.think(0.0, h);
        }
    }
}

//! Per-NPC overrides an event sets at spawn, before the brain attaches (same frame, before
//! `attach_spawned`): `NPCPlayer.VirtualInfoZone` (BradleyAPC's `AIRoot`, NPCSpawner zones) and
//! `BradleyAPC.SpawnScientist`'s `MovementTickStartDelay` / agent type. docs/server/NPCS.md
//! § Live brains.

use std::borrow::Cow;
use std::sync::Arc;

use bevy_ecs::prelude::*;
use rsf_ai::math::{V3, add, rotate};

use super::Live;
use super::data::Zone;
use crate::entity::Transform;

/// Virtual zone ids: `VIRTUAL + parent.index()`, so NPCs sharing a parent share point claims.
const VIRTUAL: usize = 1 << 32;

/// `NPCPlayer.VirtualInfoZone`: a zone whose points (`zone`, local to `parent`) ride the parent's
/// current pose. `HumanNPC.GetInformationZone` and `HumanPathFinder` return it while set.
#[derive(Component, Clone)]
pub struct VirtualInfoZone {
    pub parent: Entity,
    pub zone: Arc<Zone>,
}

/// `BradleyAPC.SpawnScientist`'s brain/navigator settings.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct SpawnOverride {
    /// `BaseAIBrain.MovementTickStartDelay` (None = the prefab's).
    pub movement_tick_start_delay: Option<f32>,
    /// Agent type "Animal", `DefaultArea` "Walkable" (else "Humanoid" / "HumanNPC"). With
    /// `AI.useUnityNavmesh` false (default) RustNative ignores agentTypeID and areaMask; only
    /// `agentTypeRadius` reads it ([`agent_type`]).
    pub road_spawned: bool,
}

pub fn set_virtual_info_zone(world: &mut World, npc: Entity, parent: Entity, zone: Arc<Zone>) {
    world.entity_mut(npc).insert(VirtualInfoZone { parent, zone });
}

pub fn clear_virtual_info_zone(world: &mut World, npc: Entity) {
    world.entity_mut(npc).remove::<VirtualInfoZone>();
}

/// Must run before the brain attaches; later calls change nothing already scheduled.
pub fn set_spawn_override(world: &mut World, npc: Entity, o: SpawnOverride) {
    world.entity_mut(npc).insert(o);
}

/// `NavMesh.GetSettingsByID("Animal").agentRadius` (globalgamemanagers NavMeshProjectSettings,
/// agentTypeID -1372625422).
const ANIMAL_AGENT_RADIUS: f32 = 0.5;

/// `SpawnScientist`'s `agentTypeID` as `RustNavMeshAgent.agentTypeRadius` reads it (Unity-braking
/// `slowDownRadius`); a road-spawned scientist is an "Animal" agent.
pub(super) fn agent_type(world: &World, e: Entity, agent: &mut Option<rsf_ai::agent::Agent>) {
    if let (Some(a), true) = (agent, world.get::<SpawnOverride>(e).is_some_and(|o| o.road_spawned)) {
        a.p.agent_type_radius = ANIMAL_AGENT_RADIUS;
    }
}

pub(super) fn tick_start_delay(world: &World, e: Entity, prefab: f32) -> f32 {
    world.get::<SpawnOverride>(e).and_then(|o| o.movement_tick_start_delay).unwrap_or(prefab)
}

pub(super) fn pose(pos: V3, q: [f32; 4], z: &Zone) -> Zone {
    let p = |l: V3| add(pos, rotate(q, l));
    let mut out = z.clone();
    for m in &mut out.move_points {
        m.pos = p(m.pos);
        m.look_at.iter_mut().for_each(|l| *l = p(*l));
    }
    for c in &mut out.cover_points {
        c.pos = p(c.pos);
        c.forward = rotate(q, c.forward);
    }
    out.position = p(out.position);
    // TODO: a virtual zone's grid (vanilla's stays where Init built it; ghost ships)
    out.grid = None;
    out
}

impl Live<'_> {
    /// The NPC's virtual zone id, if one is set and its parent still exists.
    pub(super) fn virtual_zone(&self) -> Option<usize> {
        let v = self.w.get::<VirtualInfoZone>(self.e)?;
        self.w.get::<Transform>(v.parent)?;
        Some(VIRTUAL + v.parent.index_u32() as usize)
    }

    /// Zone `zi` in world space: npcs.json's as loaded, a virtual one posed from its parent now.
    pub(super) fn zone(&self, zi: usize) -> Option<Cow<'_, Zone>> {
        if zi < VIRTUAL {
            return self.data.zones.get(zi).map(Cow::Borrowed);
        }
        let v = self.w.get::<VirtualInfoZone>(self.e).filter(|v| VIRTUAL + v.parent.index_u32() as usize == zi)?;
        let tf = self.w.get::<Transform>(v.parent)?;
        let q = crate::math::unity::euler(rsf_physics::v3(tf.rotation.x, tf.rotation.y, tf.rotation.z));
        Some(Cow::Owned(pose(super::host::v(tf.position), [q.x, q.y, q.z, q.w], &v.zone)))
    }

    /// A virtual zone's picker state, rebuilt from the current pose (nothing persists in it).
    pub(super) fn virtual_picker(&self, zi: usize) -> Option<rsf_npc::zone::Zone> {
        (zi >= VIRTUAL).then(|| self.zone(zi).map(|z| z.picker(zi))).flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::npc::brain::data::{CoverPoint, MovePoint};

    #[test]
    fn pose_follows_parent() {
        let local = Zone {
            move_points: vec![MovePoint { pos: [1.0, 0.0, 0.0], look_at: vec![[0.0, 0.0, 2.0]], active: true, ..Default::default() }],
            cover_points: vec![CoverPoint { pos: [0.0, 1.0, 0.0], forward: [0.0, 0.0, 1.0], cover_dot: 0.5, ..Default::default() }],
            ..Default::default()
        };
        let s = std::f32::consts::FRAC_1_SQRT_2;
        let z = pose([10.0, 0.0, 0.0], [0.0, s, 0.0, s], &local);
        let near = |a: V3, b: V3| (0..3).all(|i| (a[i] - b[i]).abs() < 1e-5);
        assert!(near(z.move_points[0].pos, [10.0, 0.0, -1.0]));
        assert!(near(z.move_points[0].look_at[0], [12.0, 0.0, 0.0]));
        assert!(near(z.cover_points[0].pos, [10.0, 1.0, 0.0]));
        assert!(near(z.cover_points[0].forward, [1.0, 0.0, 0.0]));
    }
}

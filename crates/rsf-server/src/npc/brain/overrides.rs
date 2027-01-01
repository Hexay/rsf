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
pub(super) const VIRTUAL: usize = 1 << 32;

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

/// `Brain.Senses.ignoreTutorialPlayers = true` before the brain starts (CH47's OnSpawnedHuman);
/// `AIBrainSenses.Init` leaves the flag as set.
#[derive(Component, Clone, Copy, Debug)]
pub struct IgnoreTutorialPlayers;

pub fn set_ignore_tutorial_players(world: &mut World, npc: Entity) {
    world.entity_mut(npc).insert(IgnoreTutorialPlayers);
}

crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "Brain.Senses.ignoreTutorialPlayers",
        read: |w, e| w.get::<super::super::Npc>(e).map(|_| crate::probe::V::from(w.get::<IgnoreTutorialPlayers>(e).is_some())),
        set: Some(|w, e, v| {
            match v.as_bool().ok_or_else(|| format!("not a bool: {v}"))? {
                true => set_ignore_tutorial_players(w, e),
                false => _ = w.entity_mut(e).remove::<IgnoreTutorialPlayers>(),
            }
            Ok(())
        }),
    }
}

/// `BaseAIBrain.disabled`, kept on the NPC so a brain that attaches later starts with it.
#[derive(Component, Clone, Copy, Debug)]
pub struct BrainDisabled;

/// port: BaseAIBrain.SetEnabled
#[crate::probe::hit]
pub fn set_enabled(world: &mut World, npc: Entity, flag: bool) {
    if flag {
        world.entity_mut(npc).remove::<BrainDisabled>();
    } else {
        world.entity_mut(npc).insert(BrainDisabled);
    }
    if let Some(mut b) = world.get_mut::<super::NpcBrain>(npc) {
        super::dump::core_mut(&mut b.kind).disabled = !flag;
    }
}

pub(super) fn disabled(world: &World, e: Entity) -> bool {
    world.get::<BrainDisabled>(e).is_some()
}

crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "<Brain>k__BackingField.disabled",
        read: |w, e| w.get::<super::super::Npc>(e).map(|_| crate::probe::V::from(disabled(w, e))),
        set: Some(|w, e, v| {
            set_enabled(w, e, !v.as_bool().ok_or_else(|| format!("not a bool: {v}"))?);
            Ok(())
        }),
    }
}

/// The prefab's senses with this NPC's spawn-time settings.
pub(super) fn senses(world: &World, e: Entity, prefab: rsf_npc::senses::Params) -> rsf_npc::senses::Params {
    rsf_npc::senses::Params { ignore_tutorial_players: prefab.ignore_tutorial_players || world.get::<IgnoreTutorialPlayers>(e).is_some(), ..prefab }
}

pub fn pose(pos: V3, q: [f32; 4], z: &Zone) -> Zone {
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
    /// The NPC's virtual zone id, if one is set and its parent still exists; a map monument's is a world zone.
    pub(super) fn virtual_zone(&self) -> Option<usize> {
        let Some(v) = self.w.get::<VirtualInfoZone>(self.e) else { return self.b.given.zone.or_else(|| self.anchored_zone_id()) };
        self.w.get::<Transform>(v.parent)?;
        Some(VIRTUAL + v.parent.index_u32() as usize)
    }

    /// The entity this NPC's virtual zone `zi` rides on.
    pub(super) fn virtual_parent(&self, zi: usize) -> Option<Entity> {
        if self.anchored_zone_id() == Some(zi) {
            return self.b.spawner.as_ref().map(|s| s.0);
        }
        self.w.get::<VirtualInfoZone>(self.e).map(|v| v.parent).filter(|p| VIRTUAL + p.index_u32() as usize == zi)
    }

    /// Zone `zi` in world space: the world's as built, a virtual one posed from its parent now.
    pub(super) fn zone(&self, zi: usize) -> Option<Cow<'_, Zone>> {
        if zi < VIRTUAL {
            return self.data.zones.get(zi).map(Cow::Borrowed);
        }
        if self.anchored_zone_id() == Some(zi) {
            return self.anchored_zone().map(Cow::Owned);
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

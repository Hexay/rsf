//! HarborProximityManager / HarborProximityEntity (the harbor pieces the cargo ship's approach
//! moves), BasePath's length and progress, and the CargoShip callers. Breadth pass: unwired; no
//! truth dump carries the managers' `Moves` yet.

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3 as PVec3, v3};

use super::CargoShip;
use crate::base::flags::RESERVED1;
use crate::entity::flags_port::{FlagsUpdateMode, start_set_flags};
use crate::math::mathf::{clamp01, lerp, max, move_towards};
use crate::math::unity::magnitude;

/// One `HarborProximityManager.MoveToMake`.
#[derive(Debug, Clone, Default)]
pub struct MoveToMake {
    pub entity_reference_point: PVec3,
    pub minimum: (PVec3, Quat),
    pub maximum: (PVec3, Quat),
    /// `Animation` keys (time, value, inTangent, outTangent).
    pub animation: Vec<[f32; 4]>,
    pub use_toggle_mode: bool,
    pub toggle_speed: f32,
    pub toggle_state: f32,
    pub cached_entity: Option<Entity>,
    pub is_moving: bool,
}

/// A `HarborProximityManager`.
#[derive(Debug, Clone, Default)]
pub struct HarborProximityManager {
    pub moves: Vec<MoveToMake>,
    pub local_normalised_state: f32,
}

fn vector3_lerp(a: PVec3, b: PVec3, t: f32) -> PVec3 {
    // TODO(exact): Vector3.Lerp is not in rsf-unity; per-component Mathf.Lerp (clamped t) here
    v3(lerp(a.x, b.x, t), lerp(a.y, b.y, t), lerp(a.z, b.z, t))
}

fn pose(world: &World, e: Entity) -> Option<(PVec3, Quat)> {
    // TODO(exact): the entity's world pose; ours keeps Euler degrees on `entity::Transform`
    let t = world.get::<crate::entity::Transform>(e)?;
    let p = v3(t.position.x, t.position.y, t.position.z);
    Some((p, crate::math::unity::euler(v3(t.rotation.x, t.rotation.y, t.rotation.z))))
}

fn set_pose(world: &mut World, e: Entity, p: PVec3, q: Quat) {
    let r = crate::math::unity::euler_angles(q);
    if let Some(mut t) = world.get_mut::<crate::entity::Transform>(e) {
        t.position = crate::math::Vec3::new(p.x, p.y, p.z);
        t.rotation = crate::math::Vec3::new(r.x, r.y, r.z);
    }
}

fn is_harbor_proximity_entity(world: &World, e: Entity) -> bool {
    let prefabs = world.get_resource::<crate::truth::Prefabs>();
    let id = world.get::<crate::entity::Networkable>(e).map(|n| n.prefab_id);
    id.and_then(|id| prefabs?.get(id)).is_some_and(|i| i.is("HarborProximityEntity"))
}

/// port: HarborProximityEntity.GetEntity — `harborEntities` in ServerInit order.
#[crate::probe::hit]
pub fn get_entity(world: &World, harbor_entities: &[Entity], world_pos: PVec3) -> Option<Entity> {
    harbor_entities.iter().copied().find(|&e| {
        pose(world, e).is_some_and(|(p, _)| magnitude(v3(p.x, world_pos.y, p.z) - world_pos) < 3.0)
    })
}

/// port: HarborProximityEntity.NotifyStart
#[crate::probe::hit]
pub fn notify_start(world: &mut World, e: Entity) {
    let scope = start_set_flags(world, e, FlagsUpdateMode::SendNetworkUpdate);
    scope.set(world, RESERVED1, true, false);
    scope.dispose(world);
}

/// port: HarborProximityEntity.NotifyEnd
#[crate::probe::hit]
pub fn notify_end(world: &mut World, e: Entity) {
    let scope = start_set_flags(world, e, FlagsUpdateMode::SendNetworkUpdate);
    scope.set(world, RESERVED1, false, false);
    scope.dispose(world);
}

impl MoveToMake {
    /// port: HarborProximityManager.MoveToMake.EvaluatePositionRotation — `(rotToApply, posToApply)`;
    /// `Application.isPlaying` is true on a server.
    #[crate::probe::hit]
    pub fn evaluate_position_rotation(&mut self, normalised_time: f32, delta_time: f32) -> (Quat, PVec3) {
        let mut num = crate::math::curve::evaluate(&self.animation, normalised_time);
        if self.use_toggle_mode {
            self.toggle_state = move_towards(self.toggle_state, num, delta_time * self.toggle_speed);
            num = self.toggle_state;
        }
        let rot = crate::math::unity::lerp(self.minimum.1, self.maximum.1, num);
        let pos = vector3_lerp(self.minimum.0, self.maximum.0, num);
        (rot, pos)
    }

    /// port: HarborProximityManager.MoveToMake.Apply
    #[crate::probe::hit]
    pub fn apply(&mut self, world: &mut World, harbor_entities: &[Entity], normalised_time: f32, delta_time: f32) {
        if self.cached_entity.is_none() {
            self.cached_entity = get_entity(world, harbor_entities, self.entity_reference_point);
        }
        let Some(e) = self.cached_entity else { return };
        let (rot, pos) = self.evaluate_position_rotation(normalised_time, delta_time);
        let Some((cur_pos, cur_rot)) = pose(world, e) else { return };
        let is_proximity = is_harbor_proximity_entity(world, e);
        if !crate::math::unity::eq_v(cur_pos, pos) || !crate::math::unity::eq(cur_rot, rot) {
            if !self.is_moving {
                self.is_moving = true;
                if is_proximity {
                    notify_start(world, e);
                }
            }
            set_pose(world, e, pos, rot);
        } else if self.is_moving {
            self.is_moving = false;
            if is_proximity {
                notify_end(world, e);
            }
        }
    }

    /// port: HarborProximityManager.MoveToMake.OnDockingEnded
    #[crate::probe::hit]
    pub fn on_docking_ended(&mut self, world: &mut World) {
        if self.is_moving {
            self.is_moving = false;
            if let Some(e) = self.cached_entity.filter(|&e| is_harbor_proximity_entity(world, e)) {
                notify_end(world, e);
            }
        }
    }
}

impl HarborProximityManager {
    /// port: HarborProximityManager.StartMovement
    #[crate::probe::hit]
    pub fn start_movement(&mut self, world: &mut World, harbor_entities: &[Entity], delta_time: f32) {
        self.local_normalised_state = 0.0;
        self.apply(world, harbor_entities, 0.0, delta_time);
    }

    /// port: HarborProximityManager.UpdateNormalisedState — the Max is overwritten at once (vanilla's).
    #[crate::probe::hit]
    pub fn update_normalised_state(&mut self, world: &mut World, harbor_entities: &[Entity], f: f32, delta_time: f32) {
        self.local_normalised_state = max(self.local_normalised_state, f);
        self.local_normalised_state = f;
        self.apply(world, harbor_entities, self.local_normalised_state, delta_time);
    }

    /// port: HarborProximityManager.EndMovement
    #[crate::probe::hit]
    pub fn end_movement(&mut self, world: &mut World, harbor_entities: &[Entity], delta_time: f32) {
        self.apply(world, harbor_entities, 0.0, delta_time);
        for m in &mut self.moves {
            m.on_docking_ended(world);
        }
    }

    /// port: HarborProximityManager.Apply
    #[crate::probe::hit]
    pub fn apply(&mut self, world: &mut World, harbor_entities: &[Entity], f: f32, delta_time: f32) {
        for m in &mut self.moves {
            m.apply(world, harbor_entities, f, delta_time);
        }
    }
}

/// port: BasePath.GetPathLength — `cached` is `cachedLength`.
#[crate::probe::hit]
pub fn get_path_length(nodes: &[PVec3], cached: &mut Option<f32>) -> f32 {
    if let Some(v) = *cached {
        return v;
    }
    if nodes.len() < 2 {
        return 0.0;
    }
    let mut len = 0.0f32;
    for i in 0..nodes.len() - 1 {
        len += magnitude(nodes[i] - nodes[i + 1]);
    }
    *cached = Some(len);
    len
}

/// port: BasePath.GetPathProgress
#[crate::probe::hit]
pub fn get_path_progress(nodes: &[PVec3], cached: &mut Option<f32>, position: PVec3) -> f32 {
    use crate::math::unity::{dot_v, normalized_v};
    let mut num = 0.0f32;
    for i in 0..nodes.len().saturating_sub(1) {
        let p2 = nodes[i];
        let p3 = nodes[i + 1];
        let n = normalized_v(p2 - p3);
        let n2 = normalized_v(p2 - position);
        let n3 = normalized_v(p3 - position);
        let num2 = magnitude(p2 - p3);
        let num3 = dot_v(n, n2);
        let num4 = dot_v(-n, n3);
        if i == 0 && num3 < 0.0 {
            return 0.0;
        }
        if num3 > -0.1 && num4 > -0.1 {
            let num5 = magnitude(p2 - position);
            return num + num5;
        }
        num += num2;
    }
    get_path_length(nodes, cached)
}

/// port: CargoShip.UpdateHarborApproachProgress — `manager` is the approach path's
/// HarborProximityManager (`TryGetComponent`), `path` its nodes.
#[crate::probe::hit]
pub fn update_harbor_approach_progress(
    world: &mut World,
    s: &CargoShip,
    path: Option<(&[PVec3], &mut Option<f32>)>,
    manager: Option<&mut HarborProximityManager>,
    harbor_entities: &[Entity],
    delta_time: f32,
) {
    let (Some((nodes, cached)), Some(m)) = (path, manager) else { return };
    if !s.approaching {
        return;
    }
    let path_length = get_path_length(nodes, cached);
    let path_progress = get_path_progress(nodes, cached, s.pos);
    m.update_normalised_state(world, harbor_entities, clamp01(path_progress / path_length), delta_time);
}

/// port: CargoShip.InitializeHarborApproach — `(harborApproachPath, proxManager)` as the harbor index.
#[crate::probe::hit]
pub fn initialize_harbor_approach(world: &World, s: &CargoShip, force_init: bool) -> Option<usize> {
    let count = world.get_resource::<super::data::CargoData>().map_or(0, |d| d.harbors.len());
    if force_init || count > 0 {
        // vanilla indexes `harbors[harborIndex]` unchecked (throws out of range)
        return Some(s.harbor_index as usize);
    }
    None
}

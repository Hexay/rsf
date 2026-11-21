//! `Construction.Target` (what the player aims at) and `Construction.Placement` (a candidate
//! pose), and `Planner.DoBuild(CreateBuilding)`'s conversion of the client's message.

use std::sync::Arc;

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3};

use super::defs::Construction;
use super::geom::{euler, euler_angles, mul, trs_point};
use crate::math::unity::transform::{Local, transform_direction, transform_point};
use super::socket_def::Socket;

/// The entity a target is on: its pose and construction (for its sockets).
#[derive(Debug, Clone)]
pub struct TargetEntity {
    pub entity: Entity,
    pub position: Vec3,
    pub rotation: Quat,
    pub prefab_id: u32,
    pub construction: Option<Arc<Construction>>,
    pub is_door: bool,
}

/// Vanilla's Construction.Target.
#[derive(Debug, Clone)]
pub struct Target {
    pub valid: bool,
    pub ray_origin: Vec3,
    pub ray_dir: Vec3,
    pub entity: Option<TargetEntity>,
    /// The socket on `entity` (index into its construction's sockets) and its definition.
    pub socket: Option<(usize, Socket)>,
    pub on_terrain: bool,
    pub position: Vec3,
    pub normal: Vec3,
    /// Euler degrees.
    pub rotation: Vec3,
    pub player: Entity,
    pub building_blocked: bool,
    pub is_holding_shift: bool,
    pub snapping_mode: i32,
    pub is_snapped: bool,
    pub snapped_position: Vec3,
    pub snapped_rotation: Vec3,
    pub should_parent: bool,
}

impl Target {
    /// port: Construction.Target.GetWorldPosition — `localToWorldMatrix.MultiplyPoint3x4(socket.position)`.
    #[crate::probe::hit]
    pub fn world_position(&self) -> Option<Vec3> {
        let (e, (_, s)) = (self.entity.as_ref()?, self.socket.as_ref()?);
        Some(trs_point(e.position, e.rotation, s.position))
    }

    /// port: Construction.Target.GetWorldRotation — a male+female socket flips (180, 0, 180)
    /// when asked for its female side.
    #[crate::probe::hit]
    pub fn world_rotation(&self, female: bool) -> Option<Quat> {
        let (e, (_, s)) = (self.entity.as_ref()?, self.socket.as_ref()?);
        let mut q = s.rotation;
        if s.male && s.female && female {
            q = mul(s.rotation, euler(rsf_physics::v3(180.0, 0.0, 180.0)));
        }
        Some(mul(e.rotation, q))
    }

    pub fn entity(&self) -> Option<Entity> {
        self.entity.as_ref().map(|t| t.entity)
    }
}

/// Vanilla's Construction.Placement.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    pub position: Vec3,
    pub rotation: Quat,
    pub is_populated: bool,
    pub should_parent: bool,
    pub parent_passed: bool,
    pub is_holding_shift: bool,
    /// `transform`: the target entity, if any.
    pub transform: Option<Entity>,
    pub ignored_entity: Option<Entity>,
}

impl Placement {
    /// port: Construction.Placement..ctor(Target)
    #[crate::probe::hit]
    pub fn new(target: &Target) -> Self {
        Self {
            position: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            is_populated: true,
            should_parent: target.should_parent,
            parent_passed: false,
            is_holding_shift: target.is_holding_shift,
            transform: target.entity(),
            ignored_entity: None,
        }
    }

    /// `default(Construction.Placement)`: not populated.
    pub fn none() -> Self {
        Self {
            position: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            is_populated: false,
            should_parent: false,
            parent_passed: false,
            is_holding_shift: false,
            transform: None,
            ignored_entity: None,
        }
    }

    /// port: Construction.Placement.ShouldIgnoreEntity
    #[crate::probe::hit]
    pub fn should_ignore(&self, e: Entity) -> bool {
        self.ignored_entity == Some(e)
    }
}

/// The client's `CreateBuilding`, entity-local values moved to world space (Planner.DoBuild:
/// `TransformPoint`/`TransformDirection`, `rotation * msg.rotation`).
#[derive(Debug, Clone, Copy)]
pub struct Aim {
    pub ray_origin: Vec3,
    pub ray_dir: Vec3,
    pub position: Vec3,
    pub normal: Vec3,
    /// Euler degrees, world.
    pub rotation: Vec3,
    pub snapped_position: Vec3,
    pub snapped_rotation: Vec3,
}

/// port: Planner.DoBuild(CreateBuilding) — the entity-relative branch. Gotcha: `msg.rotation`
/// is a `Vector3`, so `transform.rotation * msg.rotation` rotates the Euler angles as a point.
#[crate::probe::hit]
pub fn to_world(aim: Aim, pos: Vec3, rot: Quat, snapped: bool) -> Aim {
    let node = [Local { position: pos, rotation: rot, scale: Vec3::ONE }];
    let point = |p| transform_point(&node, p);
    let dir = |d| transform_direction(&node, d);
    let mut out = Aim {
        ray_origin: point(aim.ray_origin),
        ray_dir: dir(aim.ray_dir),
        position: point(aim.position),
        normal: dir(aim.normal),
        rotation: super::geom::rot(rot, aim.rotation),
        ..aim
    };
    if snapped {
        out.snapped_position = point(aim.snapped_position);
        out.snapped_rotation = euler_angles(mul(rot, euler(aim.snapped_rotation)));
    }
    out
}

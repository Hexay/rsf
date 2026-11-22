//! `HarborCraneStatic` (decor cranes: arm pose saved and loaded) and `HarborCraneContainerPickup`'s
//! move (de)serialisation and spawn-point query (HarborCraneStatic.cs, HarborCraneContainerPickup.cs).
//! The live pickup crane is `events::cargo::crane`. Breadth pass: unwired.

use rsf_physics::{Quat, Vec3, v3};
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{HarborCrane, HarborCraneQueuedMove};
use rsf_proto::generated::unityengine::{Vector3 as PVector3, Vector4};

use crate::math::unity::{euler, euler_angles};

/// `HarborCraneContainerPickup.QueuedMove`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct QueuedMove {
    pub target_entity: u64,
    pub target_world_position: Vec3,
    pub target_world_rotation: Quat,
    pub has_target: bool,
}

/// port: HarborCraneContainerPickup.CreateMove(HarborCraneContainerPickup/QueuedMove,ProtoBuf.HarborCrane/QueuedMove)
#[crate::probe::hit]
pub fn create_move_into(m: &QueuedMove, target: &mut HarborCraneQueuedMove) {
    target.has_target = m.has_target;
    target.target_entity = NetworkableId(m.target_entity);
    let p = m.target_world_position;
    target.target_world_position = PVector3 { x: p.x, y: p.y, z: p.z };
    let r = m.target_world_rotation;
    target.target_world_rotation = Vector4 { x: r.x, y: r.y, z: r.z, w: r.w };
}

/// port: HarborCraneContainerPickup.CreateMove(ProtoBuf.HarborCrane/QueuedMove)
#[crate::probe::hit]
pub fn create_move_from(from: &HarborCraneQueuedMove) -> QueuedMove {
    let p = &from.target_world_position;
    let r = &from.target_world_rotation;
    QueuedMove {
        target_entity: from.target_entity.0,
        target_world_position: v3(p.x, p.y, p.z),
        target_world_rotation: rsf_physics::quat(r.x, r.y, r.z, r.w),
        has_target: from.has_target,
    }
}

/// port: HarborCraneContainerPickup.FindNearbyContainerSpawns — `Vis.Components(position,
/// MaxMoveDistance, 1218652417)`'s spawn points (the caller's query result, as given).
#[crate::probe::hit]
pub fn find_nearby_container_spawns<T: Clone>(vis: &[T]) -> Vec<T> {
    vis.to_vec()
}

/// `HarborCraneStatic`'s arm: `ArmRoot.localEulerAngles.z` and `CraneGrab.localPosition`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StaticCrane {
    pub arm_root_local_rotation: Quat,
    pub crane_grab_local_position: Vec3,
}

/// port: HarborCraneStatic.SetArmPos — the ladder's facing and `UpdateArmSupports` are visuals
/// (TODO(exact): HarborCrane.UpdateArmSupports' transforms, if a client reads them).
#[crate::probe::hit]
pub fn set_arm_pos(c: &mut StaticCrane, angle: f32, height: f32, depth: f32) {
    c.arm_root_local_rotation = euler(v3(0.0, 0.0, angle));
    c.crane_grab_local_position = v3(depth, height, 0.0);
}

/// port: HarborCraneStatic.ServerInit — the transform handles for parallel saves only.
#[crate::probe::hit]
pub fn static_server_init() {}

/// port: HarborCraneStatic.Save — depth / height from the grab, yaw = the arm's euler z.
#[crate::probe::hit]
pub fn static_save(c: &StaticCrane) -> HarborCrane {
    HarborCrane {
        depth: c.crane_grab_local_position.x,
        height: c.crane_grab_local_position.y,
        yaw: euler_angles(c.arm_root_local_rotation).z,
        ..Default::default()
    }
}

/// port: HarborCraneStatic.Load
#[crate::probe::hit]
pub fn static_load(c: &mut StaticCrane, msg: Option<&HarborCrane>) {
    if let Some(m) = msg {
        set_arm_pos(c, m.yaw, m.height, m.depth);
    }
}

//! `PatrolHelicopter.Save`'s `helicopter` message. Its `FleeMarkerId` sync var is not sent.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, Helicopter};

use super::PatrolHeli;

fn proto(v: rsf_physics::Vec3) -> rsf_proto::generated::unityengine::Vector3 {
    rsf_proto::generated::unityengine::Vector3 { x: v.x, y: v.y, z: v.z }
}

/// port: PatrolHelicopter.Save — the rotor pivot's tilt, the spotlight target, the weakspots' health.
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, msg: &mut ProtoEntity) {
    let Some(h) = world.get::<PatrolHeli>(e) else { return };
    super::parent::save(world, h, msg);
    msg.helicopter = Some(Box::new(Helicopter {
        tilt_rot: proto(crate::math::unity::euler_angles(h.anim.rotor_pivot)),
        spotlight_vec: proto(h.spotlight_target),
        weakspothealths: h.weakspots.iter().map(|w| w.health).collect(),
        ..Default::default()
    }));
}

//! `PatrolHelicopter.Save`'s `helicopter` message. Its `FleeMarkerId` sync var is not sent.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, Helicopter};

use super::PatrolHeli;

fn proto(v: rsf_physics::Vec3) -> rsf_proto::generated::unityengine::Vector3 {
    rsf_proto::generated::unityengine::Vector3 { x: v.x, y: v.y, z: v.z }
}

/// port: PatrolHelicopter.Load — the spotlight target.
#[crate::probe::hit]
pub fn load(h: &mut PatrolHeli, msg: &ProtoEntity) {
    if let Some(m) = msg.helicopter.as_deref() {
        h.spotlight_target = rsf_physics::v3(m.spotlight_vec.x, m.spotlight_vec.y, m.spotlight_vec.z);
    }
}

/// `PatrolHelicopter.Save` of a heli; nothing for anything else.
pub fn save(world: &World, e: Entity, msg: &mut ProtoEntity) {
    if let Some(h) = world.get::<PatrolHeli>(e) {
        save_heli(world, h, msg);
    }
}

/// port: PatrolHelicopter.Save — the rotor pivot's tilt, the spotlight target, the weakspots' health.
#[crate::probe::hit]
fn save_heli(world: &World, h: &PatrolHeli, msg: &mut ProtoEntity) {
    super::parent::save(world, h, msg);
    msg.helicopter = Some(Box::new(Helicopter {
        tilt_rot: proto(h.anim.tilt_euler()),
        spotlight_vec: proto(h.spotlight_target),
        weakspothealths: h.weakspots.iter().map(|w| w.health).collect(),
        ..Default::default()
    }));
}

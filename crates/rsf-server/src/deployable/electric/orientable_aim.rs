//! `OrientableLight.pitchAmount` / `yawAmount`, saved as `rcEntity.aim`. Aiming (`SERVER_SetDir`)
//! is not ported: the aim is the loaded one, else 0 (`ResetRotation` leaves both).

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, RCEntity};
use rsf_proto::generated::unityengine::Vector3;

use crate::deployable::ctx;

/// `(pitchAmount, yawAmount)`; absent = 0.
#[derive(Component, Debug, Clone, Copy)]
pub struct OrientableAim(f32, f32);

fn is_orientable(world: &World, e: Entity) -> bool {
    ctx::prefab(world, e).is_some_and(|p| p.is("OrientableLight"))
}

/// port: OrientableLight.Load — an OrientableLight's record (`persist::load::on_spawned` checks).
#[crate::probe::hit]
pub fn load(world: &mut World, e: Entity, disk: &ProtoEntity) {
    if let Some(rc) = disk.rc_entity.as_deref() {
        world.entity_mut(e).insert(OrientableAim(rc.aim.x, rc.aim.y));
    }
}

/// port: OrientableLight.Save — `rcEntity` from the pool (ResetToPool's `identifier`/`password` "").
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, msg: &mut ProtoEntity) {
    if !is_orientable(world, e) {
        return;
    }
    let OrientableAim(pitch, yaw) = world.get::<OrientableAim>(e).copied().unwrap_or(OrientableAim(0.0, 0.0));
    let rc = msg.rc_entity.get_or_insert_with(|| Box::new(RCEntity { identifier: Some(String::new()), password: Some(String::new()), ..Default::default() }));
    rc.aim = Vector3 { x: pitch, y: yaw, z: 0.0 };
}

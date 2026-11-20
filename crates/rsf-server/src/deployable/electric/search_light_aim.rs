//! `SearchLight.aimDir`: the user's aim in the light's space, saved as `autoturret.aimDir`.

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3, v3};
use rsf_proto::generated::protobuf::{AutoTurret as ProtoTurret, Entity as ProtoEntity};
use rsf_proto::generated::unityengine::Vector3;

use crate::deployable::ctx;
use crate::math::unity::{self as u, transform};

/// `eyePoint` (bundle: `Eyes` under the root).
const EYES: Vec3 = v3(0.0, 1.229, 0.0);

/// `SearchLight.aimDir`; absent = zero (`ResetState`).
#[derive(Component, Debug, Clone, Copy)]
pub struct SearchLightAim(Vec3);

/// port: SearchLight.SetTargetAimpoint
#[crate::probe::hit]
fn set_target_aimpoint(world: &mut World, e: Entity, chain: &[transform::Local], eye: Vec3, target: Vec3) {
    let aim = transform::inverse_transform_direction(chain, u::normalized_v(target - eye));
    world.entity_mut(e).insert(SearchLightAim(aim));
}

/// `MountedUpdate`'s aim: 100 m along the user's `BodyForward` from the eye.
pub fn aim_at_user_forward(world: &mut World, e: Entity, user: Entity) {
    let chain = crate::vehicle::ballista::pose::entity_chain(world, e);
    let eye = transform::transform_point(&chain, EYES);
    let target = eye + crate::combat::player::body_forward(world, user) * 100.0;
    set_target_aimpoint(world, e, &chain, eye, target);
}

/// port: SearchLight.Load — a SearchLight's record (`persist::load::on_spawned` checks).
#[crate::probe::hit]
pub fn load(world: &mut World, e: Entity, disk: &ProtoEntity) {
    if let Some(a) = disk.autoturret.as_deref() {
        world.entity_mut(e).insert(SearchLightAim(v3(a.aim_dir.x, a.aim_dir.y, a.aim_dir.z)));
    }
}

/// port: SearchLight.Save — `autoturret.aimDir`.
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, msg: &mut ProtoEntity) {
    if !ctx::prefab(world, e).is_some_and(|p| p.is("SearchLight")) {
        return;
    }
    let aim = world.get::<SearchLightAim>(e).map_or(Vec3::ZERO, |a| a.0);
    msg.autoturret = Some(Box::new(ProtoTurret { aim_dir: Vector3 { x: aim.x, y: aim.y, z: aim.z }, ..Default::default() }));
}

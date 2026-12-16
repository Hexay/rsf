//! `AutoTurret.TryAddWeaponToTurret`: slot 0's gun re-parented onto `WeaponAttachmentPoint`, posed so
//! its muzzle sits on the socket's forward axis, generically visible with its lights on.

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3, v3};

use crate::base::flags::{RESERVED5, RESERVED8};
use crate::entity::held::{Held, attach_to_entity};
use crate::entity::{Networkable, Transform};
use crate::math::unity::{self, transform as tf};
use crate::truth::Prefabs;

/// The C# initializer of `attachedWeaponZOffsetScale` (the player turrets' prefabs: −0.25).
const Z_OFFSET_SCALE: f32 = -0.5;

/// port: AutoTurret.TryAddWeaponToTurret — after the checks (`weapon::slot0_weapon`): `SetParent`
/// onto the socket, the muzzle-aligned local pose, `SetGenericVisible(true)`, `SetLightsOn(true)`.
/// TODO(exact): sentries' rigs (`clocks::sentry::geom`) keep the zero pose; `genericVisible` and
/// `currentVisState = GenericVis` are not kept (`holster::Vis` has no GenericVis).
#[crate::probe::hit]
pub fn try_add_weapon_to_turret(world: &mut World, w: Entity, e: Entity) {
    let bone = world.resource::<crate::truth::StringPool>().get("WeaponAttachmentPoint");
    attach_to_entity(world, w, e, bone);
    let pose = (crate::clocks::sentry::geom::rig(world, e).is_none())
        .then(|| muzzle_aligned(world, w, e))
        .flatten();
    if let Some((pos, rot)) = pose
        && let Some(mut t) = world.get_mut::<Transform>(w)
    {
        t.position = pos.into();
        t.rotation = unity::euler_angles(rot).into();
    }
    if let Some(mut h) = world.get_mut::<Held>(w) {
        h.flags |= RESERVED8 | RESERVED5;
    }
}

/// The gun's local (position, rotation) under the socket. Unparented at the origin, its muzzle's
/// prefab-space pose is the muzzle's world pose.
fn muzzle_aligned(world: &World, w: Entity, e: Entity) -> Option<(Vec3, Quat)> {
    let prefab = world.resource::<Prefabs>().get(world.get::<Networkable>(w)?.prefab_id)?;
    let (mp, mr) = prefab.components.named_poses.iter().find(|(k, _)| k == "MuzzlePoint")?.1.first().copied()?;
    let z_scale = crate::deployable::ctx::prefab(world, e)
        .and_then(|p| p.io.as_ref()?.get("attachedWeaponZOffsetScale")?.as_f64())
        .map_or(Z_OFFSET_SCALE, |z| z as f32);
    let node = |position: Vec3, rotation: Quat| tf::Local { position, rotation, scale: Vec3::ONE };
    let unparented = [node(Vec3::ZERO, Quat::IDENTITY), node(mp, mr)];
    let q = unity::mul(tf::world_rotation(&unparented[..1]), unity::inverse(tf::world_rotation(&unparented)));
    let mut chain = super::aim::socket_chain(world, e);
    chain.push(node(Vec3::ZERO, Quat::IDENTITY));
    let gun = chain.len() - 1;
    let rot = tf::local_for_world(&chain, unity::mul(tf::world_rotation(&chain), q));
    chain[gun].rotation = rot;
    let muzzle = |chain: &[tf::Local]| tf::world_position(&[chain, &[node(mp, mr)]].concat());
    let v = tf::inverse_transform_point(&chain[..gun], muzzle(&chain));
    chain[gun].position = unity::scale_v(v3(-1.0, 0.0, 0.0), v.x);
    let num = unity::distance_v(muzzle(&chain), tf::world_position(&chain));
    let pos = unity::add_v(chain[gun].position, unity::scale_v(unity::scale_v(unity::FORWARD, num), z_scale));
    Some((pos, rot))
}

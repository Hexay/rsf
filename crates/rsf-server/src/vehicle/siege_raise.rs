//! A tipped-over siege tower and the raise command that rights it (`SiegeTower.CheckIfTipped`, `SV_RequestRaise`).
//! TODO(exact): ServerInit's DisablePhysics and EnablePhysics 1 s later; the tower's wheels, without which physx holds no
//! body for it (`physx::rides`): until then no tower falls or rises by itself.

use bevy_ecs::prelude::*;
use rsf_net::RpcMessage;
use rsf_physics::Vec3;

use crate::base::flags::{self, RESERVED16, RESERVED18};
use crate::entity::rpc_server::RpcError;
use crate::rpc_surface::dispatch;

const KEY: &str = "SiegeTower.SV_RequestRaise";
pub const CHECK_IF_TIPPED: &str = "SiegeTower.CheckIfTipped";

/// `shouldRaise` and `raiseTimer`; on every siege tower from ServerInit on, never saved.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct Raise {
    pub wanted: bool,
    pub timer: f32,
}

/// port: SiegeTower.ServerInit — `InvokeRepeating(CheckIfTipped, 0f, 2f)`.
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    if super::prefab(world, e).is_some_and(|i| i.is("SiegeTower")) {
        world.entity_mut(e).insert(Raise::default());
        crate::entity::invoke_handler::invoke_randomized(world, e, CHECK_IF_TIPPED, 0.0, 2.0, 0.0);
    }
}

fn up(world: &World, e: Entity) -> Vec3 {
    crate::entity::bounds::world_frame(world, e).1.rotate(Vec3::UP)
}

/// Its simulated body's angular velocity; none without one.
#[cfg(feature = "physx")]
fn angular_velocity(world: &World, e: Entity) -> Option<Vec3> {
    crate::item_physics::physx::push::spin(world, e)
}

#[cfg(not(feature = "physx"))]
fn angular_velocity(_: &World, _: Entity) -> Option<Vec3> {
    None
}

/// port: BaseVehicle.IsFlipping
#[crate::probe::hit]
fn is_flipping(world: &World, e: Entity) -> bool {
    let spins = angular_velocity(world, e).is_some_and(|w| w.x > 0.5 || w.z > 0.5);
    !super::base_vehicle::is_flipped(world, e) && (spins || up(world, e).y <= 0.4)
}

/// port: SiegeTower.CheckIfTipped — `Reserved18` tipping, `Reserved16` tipped, in one update.
#[crate::probe::hit]
pub fn check_if_tipped(world: &mut World, e: Entity) {
    use crate::entity::flags_port::{FlagsUpdateMode, start_set_flags};
    let (tipping, tipped) = (is_flipping(world, e), super::base_vehicle::is_flipped(world, e));
    let scope = start_set_flags(world, e, FlagsUpdateMode::SendNetworkUpdate);
    if flags::has(world, e, RESERVED18) != tipping {
        scope.set(world, RESERVED18, tipping, false);
    }
    if flags::has(world, e, RESERVED16) != tipped {
        scope.set(world, RESERVED16, tipped, false);
    }
    scope.dispose(world);
}

/// `false` when `msg` is another call.
pub fn on_rpc(world: &mut World, player: Entity, target: Entity, msg: &RpcMessage) -> Result<bool, RpcError> {
    let Some(decl) = dispatch::decl_for(world, target, msg.name_id).filter(|d| d.key == KEY) else { return Ok(false) };
    if dispatch::conditions(world, player, target, decl, msg)? {
        request_raise(world, target);
    }
    Ok(true)
}

/// port: SiegeTower.SV_RequestRaise — `AlignRotationToZero` is never invoked in this build.
#[crate::probe::hit]
fn request_raise(world: &mut World, tower: Entity) {
    if !flags::has(world, tower, RESERVED16) {
        return;
    }
    #[cfg(feature = "physx")]
    if let Some(body) = crate::item_physics::physx::push::body(world, tower) {
        crate::item_physics::physx::push::wake(world, tower, &body);
    }
    if let Some(mut r) = world.get_mut::<Raise>(tower) {
        *r = Raise { wanted: true, timer: 0.0 };
    }
}

/// The towers' FixedUpdates.
#[cfg(feature = "physx")]
pub fn fixed_step(world: &mut World) {
    let mut q = world.query::<(Entity, &Raise)>();
    let raised: Vec<Entity> = q.iter(world).filter(|(_, r)| r.wanted).map(|(e, _)| e).collect();
    for e in raised {
        upright_if_raise(world, e);
    }
}

/// port: SiegeTower.UprightIfRaise — on the body PhysX holds. Gotcha: past 5 s the first branch always wins, so vanilla
/// never ends a raise.
#[cfg(feature = "physx")]
#[crate::probe::hit]
fn upright_if_raise(world: &mut World, e: Entity) {
    use crate::item_physics::physx::push;
    use crate::math::unity as u;
    let (Some(body), Some(w)) = (push::body(world, e), angular_velocity(world, e)) else { return };
    let Some(upright) = super::prefab(world, e).and_then(|i| i.io.as_ref()?.get("uprightAngle")?.as_f64()) else { return };
    let (up, Some(mut r)) = (up(world, e), world.get::<Raise>(e).copied()) else { return };
    if up.y.abs() > upright as f32 || r.timer > 5.0 {
        push::set_angular_damping(world, e, &body, 0.95);
    } else if up.y.abs() > 1.0 || r.timer > 15.0 {
        r.wanted = false;
        push::set_angular_damping(world, e, &body, 0.05);
    }
    let lhs = u::rotate(u::angle_axis(u::magnitude(w) * 57.29578 * 100.0 / 350.0, w), up);
    let n = u::normalized_v(lhs);
    let dot = n.x * 0.0 + n.y * 1.0 + n.z * 0.0;
    let num = 1.0 - rsf_unity::mathf::clamp01((dot + 1.0) / 2.0);
    let c = u::cross_v(lhs, Vec3::UP);
    let torque = |v: f32| v * num * 350.0 * 350.0;
    push::add_torque(world, &body, [torque(c.x), torque(c.y), torque(c.z)]);
    r.timer += crate::item_physics::FIXED_DT;
    world.entity_mut(e).insert(r);
}

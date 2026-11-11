//! A gun's `BaseMountable` overrides (mount, dismount, the mount gate, parenting, the rider's
//! input) and its `CLIENT_ReceiveAimDir` sync.

use bevy_ecs::prelude::*;

use super::checks::{has_ground, pitch_forward};
use super::pose::{self, entity_chain};
use super::{Gun, commit};
use crate::entity::player::Player;
use crate::entity::rpc::{rpc_to_group, vector_arg};
use crate::math::unity::{self as u, transform};
use crate::sim::SimTime;
use crate::truth::StringPool;

/// `Vector3.Angle` between the last sent and the current aim above which `SendAimDir` sends.
const SEND_ANGLE: f32 = 0.03;

/// port: BallistaGun.OnPlayerMounted — the aim starts where the pitch node points (a gun aligned
/// to its parent keeps it parent-local), is sent at once, then every 0.2 ± 0.05 s.
#[crate::probe::hit]
pub fn on_mounted(world: &mut World, seat: Entity) {
    let Some(mut gun) = world.get::<Gun>(seat).cloned() else { return };
    let _probe = crate::probe::call(world, "BallistaGun.OnPlayerMounted", |w| pose::nodes_probe(w, seat, &gun));
    super::collider::toggle(world, seat, true);
    gun.aim_dir = pitch_forward(world, seat, &gun);
    if gun.def.fields.align_rotation_to_parent
        && let Some(p) = pose::parent(world, seat)
    {
        gun.aim_dir = transform::inverse_transform_direction(&entity_chain(world, p), gun.aim_dir);
    }
    commit(world, seat, gun);
    send_aim_dir_immediate(world, seat, false);
    let delay = crate::rand::range(world, "BallistaGun.OnPlayerMounted", 0.0, 1.0);
    let now = world.resource::<SimTime>().seconds();
    if let Some(mut g) = world.get_mut::<Gun>(seat) {
        g.next_send_aim = Some(now + delay);
    }
}

/// port: BallistaGun.OnPlayerDismounted — a reload stops, so does the `SendAimDir` invoke.
#[crate::probe::hit]
pub fn on_dismounted(world: &mut World, seat: Entity) {
    super::collider::toggle(world, seat, false);
    if crate::base::flags::has(world, seat, crate::base::flags::RESERVED4) {
        super::reload::stop_reload(world, seat);
    }
    if let Some(mut g) = world.get_mut::<Gun>(seat) {
        g.next_send_aim = None;
    }
}

/// port: BallistaGun.AttemptMount — both wheels need ground (`HasGround`), then base's seat
/// clipping check; not a gun: true.
#[crate::probe::hit]
pub fn can_attempt_mount(world: &World, seat: Entity) -> bool {
    let Some(gun) = world.get::<Gun>(seat) else { return true };
    has_ground(world, seat, gun, gun.def.right_ground)
        && has_ground(world, seat, gun, gun.def.left_ground)
        && !super::clipping::is_seat_clipping(world, seat, gun)
}

/// port: BallistaGun.OnParentChanging — a gun without an aim takes its new parent's forward. A
/// spawned child's `transform.localRotation` is its `Parented` one from here on.
#[crate::probe::hit]
pub fn on_parent_changing(world: &mut World, e: Entity, parent: Entity) {
    let Some(mut gun) = world.get::<Gun>(e).cloned() else { return };
    if let Some(p) = world.get::<crate::weapons::world_object::Parented>(e).filter(|p| p.bone == 0) {
        gun.pose.root = transform::store(p.local_rot);
    }
    if u::eq_v(gun.aim_dir, rsf_physics::Vec3::ZERO) {
        gun.aim_dir = pose::forward_of(&entity_chain(world, parent));
    }
    world.entity_mut(e).insert(gun);
}

/// port: BallistaGun.PlayerServerInput → UpdateManualAim with the rider's current input.
#[crate::probe::hit]
pub fn player_server_input(world: &mut World, player: Entity, seat: Entity) {
    if world.get::<Gun>(seat).is_none() {
        return;
    }
    super::tick_pins::before_input(world, seat);
    let Some(mut gun) = world.get::<Gun>(seat).cloned() else { return };
    let Some((held, mouse)) = world.get::<Player>(player).map(|p| (p.buttons.0, p.mouse_delta)) else { return };
    super::aim::update_manual_aim(world, seat, &mut gun, held, mouse.into());
    commit(world, seat, gun);
}

/// port: BallistaGun.SendAimDir
#[crate::probe::port(this = e)]
pub fn send_aim_dir(world: &mut World, e: Entity) {
    let Some(g) = world.get::<Gun>(e) else { return };
    if u::eq_v(g.last_sent, rsf_physics::Vec3::ZERO) || u::angle_v(g.last_sent, g.aim_dir) > SEND_ANGLE {
        send_aim_dir_immediate(world, e, false);
    }
}

/// port: BallistaGun.SendAimDirImmediate — `CLIENT_ReceiveAimDir(Vector3 aimDir, bool force)` to
/// the network group.
#[crate::probe::hit]
pub fn send_aim_dir_immediate(world: &mut World, e: Entity, force: bool) {
    let Some(mut g) = world.get_mut::<Gun>(e) else { return };
    g.last_sent = g.aim_dir;
    let aim = g.aim_dir;
    let mut args = vector_arg(aim.into());
    args.push(u8::from(force));
    let name = world.resource::<StringPool>().get("CLIENT_ReceiveAimDir");
    rpc_to_group(world, e, name, args);
}

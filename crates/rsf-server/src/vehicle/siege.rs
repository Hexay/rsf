//! Siege weapons (`BaseSiegeWeapon`, `BatteringRam`; the catapult's own RPCs: `super::catapult`, the ram's door:
//! `super::ram_door`): pulling and the ram's attack swing. The forces these put on the body (pull, recoil)
//! are vanilla's rigidbody, which a replay's pinned poses carry (`super::track`).

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;

use super::ram_door;
use crate::base::flags::{self, BUSY, RESERVED12};
use crate::entity::bounds::world_frame;
use crate::entity::net_cached::with_query;
use crate::entity::player::{Player, flags as pflags, life};
use crate::entity::rpc::rpc_to_group;
use crate::entity::Transform;
use crate::rpc_surface::{Guard, guards::test};
use crate::truth::StringPool;

/// `BaseSiegeWeapon.pullingPlayer` and `localPullPosition`.
#[derive(Component, Debug, Clone, Copy)]
pub struct Puller {
    player: Entity,
    local: PVec3,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Rpc {
    StartPulling,
    StopPulling,
    OpenDoor,
    CloseDoor,
    WantsAttack,
}

/// port: BaseSiegeWeapon.IsWaterlogged — its `waterloggedPoint` under water.
#[crate::probe::hit]
pub fn is_waterlogged(world: &World, e: Entity) -> bool {
    let Some(point) = super::prefab(world, e).and_then(|i| i.components.waterlogged) else { return false };
    let (p, q) = world_frame(world, e);
    crate::item_physics::live_water::test(world, p + q.rotate(point), true, true, Some(e))
}

fn rpc_of(world: &World, name: u32) -> Option<Rpc> {
    let pool = world.resource::<StringPool>();
    [
        ("SERVER_StartPulling", Rpc::StartPulling),
        ("SERVER_StopPulling", Rpc::StopPulling),
        ("RPC_OpenDoor", Rpc::OpenDoor),
        ("RPC_CloseDoor", Rpc::CloseDoor),
        ("SERVER_WantsAttack", Rpc::WantsAttack),
    ]
    .into_iter()
    .find(|(n, _)| pool.get(n) == name)
    .map(|(_, r)| r)
}

fn is(world: &World, e: Entity, t: &str) -> bool {
    super::prefab(world, e).is_some_and(|p| p.is(t))
}

/// The siege RPCs; `false` when `name` is none of them or the target is not that type.
pub fn on_rpc(world: &mut World, player: Entity, target: Entity, name: u32) -> bool {
    let Some(rpc) = rpc_of(world, name) else { return false };
    match rpc {
        Rpc::StartPulling | Rpc::StopPulling if !is(world, target, "BaseSiegeWeapon") => return false,
        Rpc::OpenDoor | Rpc::CloseDoor | Rpc::WantsAttack if !is(world, target, "BatteringRam") => return false,
        _ => {}
    }
    match rpc {
        Rpc::StartPulling if test(world, player, target, name, Guard::distance(3.0)) => start_pulling(world, player, target),
        Rpc::StopPulling => {
            if world.get::<Puller>(target).is_some_and(|p| p.player == player) {
                stop_pulling(world, target);
            }
        }
        Rpc::OpenDoor if test(world, player, target, name, Guard::distance(3.0)) => {
            if crate::base::door::can_interact(world, player, true) && ram_door::can_open(world, target) {
                ram_door::open(world, target);
            }
        }
        Rpc::CloseDoor if test(world, player, target, name, Guard::distance(3.0)) => {
            if crate::base::door::can_interact(world, player, true) && ram_door::can_close(world, target) {
                ram_door::close(world, target);
            }
        }
        Rpc::WantsAttack if test(world, player, target, name, Guard::distance(3.0)) => wants_attack(world, player, target),
        _ => tracing::debug!(target: "rsf_server::validate", "siege RPC: attribute guard"),
    }
    true
}

pub(super) fn alive_awake(world: &World, p: Entity) -> bool {
    world.get::<Player>(p).is_some_and(|p| p.lifestate == life::ALIVE && !p.has(pflags::SLEEPING))
}

pub(super) fn pos(world: &World, e: Entity) -> PVec3 {
    world.get::<Transform>(e).map_or(PVec3::ZERO, |t| t.position.into())
}

/// port: BaseSiegeWeapon.SERVER_StartPulling — 3 calories, the pull
/// point in the weapon's frame, `Reserved12`. `IsStandingOnEntity` and player modifiers are not
/// modelled.
/// port: BaseSiegeWeapon.CanPullNow
/// port: BaseSiegeWeapon.StartPulling
#[crate::probe::hit]
fn start_pulling(world: &mut World, player: Entity, target: Entity) {
    let mounted = world.get::<super::Mounted>(player).is_some();
    if flags::has(world, target, RESERVED12) || world.get::<Puller>(target).is_some() || mounted || !crate::base::door::can_interact(world, player, false) {
        tracing::debug!(target: "rsf_server::validate", "SERVER_StartPulling: CanPullNow");
        return;
    }
    if let Some(mut m) = world.get_mut::<crate::metabolism::Metabolism>(player) {
        m.calories.subtract(3.0);
    }
    crate::metabolism::send::send_changes(world, player);
    let (p, q) = world_frame(world, target);
    let local = q.rotate_inv(pos(world, player) - p);
    world.entity_mut(target).insert(Puller { player, local });
    flags::set(world, target, RESERVED12, true);
}

/// port: BaseSiegeWeapon.StopPulling
#[crate::probe::hit]
fn stop_pulling(world: &mut World, target: Entity) {
    world.entity_mut(target).remove::<Puller>();
    let id = world.resource::<StringPool>().get("CLIENT_StopPulling");
    rpc_to_group(world, target, id, Vec::new());
    flags::set(world, target, RESERVED12, false);
}

/// port: BatteringRam.SERVER_WantsAttack — `CLIENT_Attack`, the head's scan and impact
/// (`ram_attack`), `Busy` for `timeBetweenFire`. The driver's `InSafeZone` is not modelled.
/// port: BatteringRam.CanAttack
#[crate::probe::hit]
pub(crate) fn wants_attack(world: &mut World, player: Entity, ram: Entity) {
    let driver = super::seats_of(world, ram)
        .into_iter()
        .filter(|&s| super::is_driver_seat(world, ram, s))
        .find_map(|s| super::mount::mounted_on(world, s));
    if driver != Some(player) || flags::has(world, ram, BUSY) {
        tracing::debug!(target: "rsf_server::validate", "SERVER_WantsAttack: not the driver or busy");
        return;
    }
    if !flags::has(world, ram, flags::ON) || flags::has(world, ram, flags::BROKEN) {
        tracing::debug!(target: "rsf_server::validate", "SERVER_WantsAttack: CanAttack (off or broken)");
        return;
    }
    let id = world.resource::<StringPool>().get("CLIENT_Attack");
    rpc_to_group(world, ram, id, Vec::new());
    flags::set(world, ram, BUSY, true);
    let every = super::prefab(world, ram).and_then(|p| p.fields.vehicle.as_ref()).map_or(4.5, |v| v.time_between_fire);
    super::ram_attack::start(world, ram, player, every);
}

/// Per frame: `DoPullAction` (the puller strays a metre from its pull point, dies or sleeps:
/// `StopPulling`).
pub fn frame(world: &mut World) {
    let pulls: Vec<(Entity, Puller)> = with_query::<(Entity, &Puller), (), _>(world, |q, world| q.iter(world).map(|(e, p)| (e, *p)).collect());
    for (e, p) in pulls {
        let (o, q) = world_frame(world, e);
        let at = o + q.rotate(p.local);
        if !alive_awake(world, p.player) || (pos(world, p.player) - at).length() >= 1.0 {
            stop_pulling(world, e);
        }
    }
}

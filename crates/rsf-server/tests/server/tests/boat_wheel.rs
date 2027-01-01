//! A steering wheel deployed in a station's build area: its privilege's list, its code lock, and who may build,
//! demolish, clear and finish there.

use std::time::Duration;

use bevy_ecs::prelude::Entity;
use rsf_net::{Packet, Payload, RpcMessage};
use rsf_physics::v3 as pv3;

use super::boat_block::{BOAT, CLIENT_ON_DEPLOYED, FINISH_EFFECT, HULL, PRIVILEGE, SAIL, SPOT, STATION, WHEEL, call, deploy, lab, place};
use super::building::aim;
use super::building_harness::*;
use super::harness::packets;
use crate::base::flags::{LOCKED, ON};
use crate::deployable::ctx;
use crate::entity::player::Player;
use crate::entity::saved::Restored;

/// The fixture player's SteamID.
const ME: u64 = 7;
const STRANGER: u64 = 8;
const STATION_ITEM: i32 = 7003;
/// On the netting, within the 3 m of the wheel's RPCs and beside the hull at `SPOT`.
const WHEEL_AT: rsf_physics::Vec3 = pv3(SPOT.x + 2.0, SPOT.y, SPOT.z + 2.0);

/// A wheel deployed by the player beside the first hull's place, and what was sent.
fn deploy_wheel(b: &mut Builder) -> (Entity, Vec<Packet>) {
    let held = b.hold("steeringwheel.boat");
    let m = aim(b, WHEEL, WHEEL_AT, pv3(0.0, 1.0, 0.0), 0.0);
    let ps = b.place(held, &m);
    let found = b.spawned(WHEEL);
    assert_eq!(found.len(), 1, "no wheel: {:?}", commands(&ps));
    (found[0].1, ps)
}

fn users(b: &Builder) -> Vec<u64> {
    let privilege = b.spawned(PRIVILEGE)[0].1;
    let r = b.h.sim.world().get::<Restored>(privilege).unwrap();
    r.0.building_privilege.as_deref().map_or_else(Vec::new, |p| p.users.iter().map(|u| u.userid).collect())
}

/// From here on the connection plays another account.
pub(super) fn become_user(b: &mut Builder, id: u64) {
    let p = b.player();
    b.h.sim.world_mut().get_mut::<Player>(p).unwrap().userid = id;
}

fn mount(b: &mut Builder, wheel: Entity) {
    let p = b.player();
    let w = b.h.sim.world_mut();
    let at = crate::entity::bounds::position(w, p).unwrap();
    crate::vehicle::mount::mount_player(w, p, wheel, at.into());
}

fn send(b: &mut Builder, e: Entity, key: &str, args: Vec<u8>) -> Vec<Packet> {
    let name_id = *crate::rpc_surface::by_id().iter().find(|(_, d)| d.iter().any(|d| d.key == key)).unwrap().0;
    let entity = ctx::net_id(b.h.sim.world(), e);
    let mut out = b.h.send(1, RpcMessage { entity, name_id, args }.encode().unwrap());
    out.extend(b.h.advance(Duration::from_millis(400)));
    packets(&out, 1)
}

#[test]
fn a_deployed_wheel_lists_its_deployer() {
    let (mut b, _) = lab(true);
    let (_, ps) = deploy_wheel(&mut b);
    let first = snapshot(&ps, PRIVILEGE).expect("the privilege");
    // accept-boats-v3's first privilege snapshot has the deployer already
    assert_eq!(first.building_privilege.unwrap().users.iter().map(|u| u.userid).collect::<Vec<_>>(), [ME]);
    assert!(ps.iter().any(|p| matches!(p, Packet::RpcMessage(m) if m.name_id == CLIENT_ON_DEPLOYED)));
    let wheel = snapshot(&ps, WHEEL).unwrap().steering_wheel.expect("SteeringWheel.Save");
    assert!(!wheel.has_lock);
    assert_eq!(users(&b), [ME]);
    place(&mut b, SPOT);
    assert_eq!(b.spawned(HULL).len(), 1, "the owner goes on building");
}

#[test]
fn a_stranger_may_not_build_beside_the_wheel() {
    let (mut b, _) = lab(true);
    deploy_wheel(&mut b);
    become_user(&mut b, STRANGER);
    let ps = place(&mut b, SPOT);
    assert!(b.spawned(HULL).is_empty());
    assert!(commands(&ps).iter().any(|c| c.contains("error_buildpermission")), "{:?}", commands(&ps));
}

#[test]
fn a_stranger_may_not_finish_clear_or_demolish() {
    let (mut b, station) = lab(true);
    deploy_wheel(&mut b);
    place(&mut b, SPOT);
    let hull = b.spawned(HULL)[0].1;
    become_user(&mut b, STRANGER);
    call(&mut b, station, "BoatBuildingStation.ClearArea");
    assert_eq!(b.spawned(HULL).len(), 1, "CanClearArea");
    b.h.advance(Duration::from_secs(6));
    send(&mut b, station, "BoatBuildingStation.FinishBuilding", vec![]);
    let busy = ctx::has(b.h.sim.world(), station, crate::base::flags::BUSY);
    assert!(!busy && ctx::has(b.h.sim.world(), station, ON), "FinishBuilding never ran");
    send(&mut b, hull, "DecayEntity.DoDemolish", vec![]);
    assert_eq!(b.spawned(HULL).len(), 1, "HasDemolishPrivilege");
    // a listed player is not the block's owner, but the wheel lets them
    let privilege = b.spawned(PRIVILEGE)[0].1;
    crate::privilege::vehicle_privilege::add_player(b.h.sim.world_mut(), privilege, STRANGER);
    send(&mut b, hull, "DecayEntity.DoDemolish", vec![]);
    assert!(b.spawned(HULL).is_empty(), "CanPlayerDemolish");
}

/// BoatBuildingStation.cs:529: a refused finish forgets the wheel, and with it who may build.
#[test]
fn a_refused_finish_forgets_the_wheel() {
    let (mut b, station) = lab(true);
    deploy_wheel(&mut b);
    call(&mut b, station, "BoatBuildingStation.FinishBuilding");
    assert!(ctx::has(b.h.sim.world(), station, ON), "a wheel alone is no boat");
    become_user(&mut b, STRANGER);
    place(&mut b, SPOT);
    assert_eq!(b.spawned(HULL).len(), 1);
}

/// SocketMod_SphereCheck.cs:74: a check that wants nothing there names what it found.
#[test]
fn a_sail_on_the_wheel_is_blocked_by_it() {
    let (mut b, _) = lab(true);
    deploy_wheel(&mut b);
    let held = b.hold("sail");
    let m = aim(&b, SAIL, WHEEL_AT, pv3(0.0, 1.0, 0.0), 0.0);
    let ps = b.place(held, &m);
    assert!(b.spawned(SAIL).is_empty());
    assert!(commands(&ps).iter().any(|c| c.contains("Blocked by steeringwheel.boat")), "{:?}", commands(&ps));
}

/// SteeringWheel.cs:680: the boat is finished, the station goes back into the builder's inventory, its netting leaves the boat alone.
#[test]
fn a_finish_from_the_wheel_gives_the_station_back() {
    let (mut b, _) = lab(true);
    place(&mut b, SPOT);
    let wheel = deploy(&mut b, WHEEL, -0.5, 90.0);
    deploy(&mut b, SAIL, 0.5, 0.0);
    b.h.advance(Duration::from_secs(6));
    super::boat_edit::stand(&mut b, wheel, pv3(0.0, 0.8, 1.0));
    let ps = send(&mut b, wheel, "SteeringWheel.RequestFinishBuildingFromWheel", vec![]);
    assert_eq!((b.spawned(BOAT).len(), b.spawned(HULL).len(), b.spawned(STATION).len()), (1, 1, 0));
    assert_eq!(b.amount(STATION_ITEM), 1);
    let id = ctx::net_id(b.h.sim.world(), wheel);
    assert!(ps.iter().any(|p| matches!(p, Packet::Effect(e) if e.0.pooledstringid == FINISH_EFFECT && e.0.entity.0 == id)));
}

#[test]
fn the_list_is_changed_from_the_seat_only() {
    let (mut b, _) = lab(true);
    let (wheel, _) = deploy_wheel(&mut b);
    let privilege = b.spawned(PRIVILEGE)[0].1;
    send(&mut b, privilege, "VehiclePrivilege.ClearList", vec![]);
    assert_eq!(users(&b), [ME], "not seated");
    mount(&mut b, wheel);
    send(&mut b, privilege, "VehiclePrivilege.ClearList", vec![]);
    assert!(users(&b).is_empty());
    send(&mut b, privilege, "VehiclePrivilege.AddSelfAuthorize", vec![]);
    assert_eq!(users(&b), [ME]);
    send(&mut b, privilege, "VehiclePrivilege.RemoveSelfAuthorize", vec![]);
    assert!(users(&b).is_empty());
}

#[test]
fn a_code_locks_the_wheel_and_lists_who_knows_it() {
    let code = |s: &str| ctx::Args::new().string(s).0;
    let (mut b, _) = lab(true);
    let (wheel, _) = deploy_wheel(&mut b);
    send(&mut b, wheel, "SteeringWheel.RPC_RequestAddLock", code("12a4"));
    assert!(!ctx::has(b.h.sim.world(), wheel, LOCKED), "four digits only");
    let ps = send(&mut b, wheel, "SteeringWheel.RPC_RequestAddLock", code("1234"));
    assert!(ctx::has(b.h.sim.world(), wheel, LOCKED));
    let sent = snapshot(&ps, WHEEL).unwrap().steering_wheel.unwrap();
    assert!(sent.has_lock);
    assert!(sent.lock_code.is_none_or(|c| c.is_empty()), "the code is for the disk");

    become_user(&mut b, STRANGER);
    let p = b.player();
    let before = crate::combat::health_port::get_health(b.h.sim.world(), p);
    send(&mut b, wheel, "SteeringWheel.RPC_TryMountWithKeycode", code("9999"));
    assert_eq!(users(&b), [ME]);
    assert!(crate::combat::health_port::get_health(b.h.sim.world(), p) < before, "a wrong code shocks");
    send(&mut b, wheel, "SteeringWheel.RPC_TryMountWithKeycode", code("1234"));
    assert_eq!(users(&b), [ME, STRANGER]);
}

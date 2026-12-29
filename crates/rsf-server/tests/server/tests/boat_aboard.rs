//! `PlayerBoat.CheckForPlayersAboard` on `boat_block`'s finished boat: its sail comes up once nobody is aboard; and its
//! wheel's steering, which a power-down resets.

use std::time::Duration;

use bevy_ecs::prelude::Entity;

use super::boat_block::{BOAT, HULL, SAIL, SPOT, WHEEL, call, deploy, lab, place};
use super::building_harness::Builder;
use super::harness::packets;
use crate::base::flags::{RESERVED3, RESERVED17};
use crate::deployable::ctx;
use crate::vehicle::player_boat_steering as steering;

/// `moderatorid` for the player: `steam_clients` first, it takes SteamIDs only.
pub(super) fn make_admin(b: &mut Builder) {
    let id = b.h.sim.world().get::<crate::entity::player::Player>(b.player()).unwrap().userid;
    assert!(b.h.sim.console(&format!("moderatorid {id}")).unwrap().starts_with("Added moderator"));
}

pub(super) struct Aboard {
    pub(super) b: Builder,
    station: Entity,
    pub(super) boat: Entity,
    pub(super) hull: Entity,
    pub(super) wheel: Entity,
    sail: Entity,
    pub(super) player: Entity,
}

/// The finished boat, its sail up again, the player beside it.
pub(super) fn finished() -> Aboard {
    let (mut b, station) = lab(true);
    let player = crate::admin::active_players(b.h.sim.world_mut())[0];
    place(&mut b, SPOT);
    let hull = b.spawned(HULL)[0].1;
    let wheel = deploy(&mut b, WHEEL, -0.5, 90.0);
    let sail = deploy(&mut b, SAIL, 0.5, 0.0);
    call(&mut b, station, "BoatBuildingStation.FinishBuilding");
    let boat = b.spawned(BOAT)[0].1;
    b.h.advance(Duration::from_secs(4));
    Aboard { b, station, boat, hull, wheel, sail, player }
}

impl Aboard {
    /// The sail lowered, then `secs` on: is it still?
    fn stays_lowered(&mut self, secs: u64) -> bool {
        ctx::set(self.b.h.sim.world_mut(), self.sail, RESERVED3, true);
        for _ in 0..secs * 10 {
            self.b.h.advance(Duration::from_millis(100));
        }
        ctx::has(self.b.h.sim.world(), self.sail, RESERVED3)
    }

    /// `ReceiveClientRotation(rotation)`; the wheel's `SyncVar` values sent.
    fn turn(&mut self, rotation: f32) -> Vec<f32> {
        let key = "SteeringWheel.ReceiveClientRotation";
        let name_id = *crate::rpc_surface::by_id().iter().find(|(_, d)| d.iter().any(|d| d.key == key)).unwrap().0;
        let entity = ctx::net_id(self.b.h.sim.world(), self.wheel);
        let rpc = rsf_net::RpcMessage { entity, name_id, args: rotation.to_le_bytes().to_vec() };
        let out = self.b.h.send(1, rsf_net::Payload::encode(&rpc).unwrap());
        let sent = packets(&out, 1).into_iter().filter_map(|p| match p {
            rsf_net::Packet::SyncVar(s) if s.entity == entity => Some(f32::from_le_bytes(s.value.try_into().unwrap())),
            _ => None,
        });
        sent.collect()
    }
}

#[test]
fn a_boat_nobody_is_on_raises_its_sail() {
    let mut a = finished();
    assert!(!a.stays_lowered(6), "CheckForPlayersAboard every 2 s, RaiseDuration 2.5 s");
}

#[test]
fn a_driver_keeps_the_sail_down() {
    let mut a = finished();
    ctx::set(a.b.h.sim.world_mut(), a.boat, RESERVED17, true);
    assert!(a.stays_lowered(6));
}

#[test]
fn a_player_standing_on_the_hull_is_parented_and_keeps_the_sail_down() {
    let mut a = finished();
    let w = a.b.h.sim.world_mut();
    let deck = crate::entity::bounds::position(w, a.hull).unwrap();
    crate::entity::antihack::teleport(w, a.player, crate::math::Vec3::new(deck.x + 1.2, deck.y, deck.z + 1.2));
    assert!(a.stays_lowered(6), "somebody aboard");
    let w = a.b.h.sim.world();
    assert_eq!(crate::parent::of(w, a.player).map(|p| p.entity), Some(a.boat), "TriggerParent on the hull");
}

#[test]
fn a_swimmer_at_the_hull_is_carried_until_the_boat_dies() {
    let mut a = finished();
    let w = a.b.h.sim.world_mut();
    // the bed 5 m down, the hull at sea level
    w.resource_mut::<crate::world::WorldInfo>().height = crate::world::HeightMap::new(1000, 2, vec![16_219; 4]).unwrap();
    let deck = crate::entity::bounds::position(w, a.hull).unwrap();
    w.get_mut::<crate::entity::Transform>(a.boat).unwrap().position.y -= deck.y;
    crate::entity::colliders::move_colliders(w, a.boat);
    crate::entity::antihack::teleport(w, a.player, crate::math::Vec3::new(deck.x + 1.2, -1.3, deck.z + 1.2));
    assert!(crate::entity::standing::is_swimming(w, a.player));
    a.b.h.advance(Duration::from_millis(200));
    let on = |a: &Aboard| crate::parent::of(a.b.h.sim.world(), a.player).map(|p| p.entity);
    assert_eq!(on(&a), Some(a.boat), "Init: SetShouldTriggersParentSwimmers(true)");
    crate::vehicle::player_boat_damage::on_died(a.b.h.sim.world_mut(), a.boat);
    let w = a.b.h.sim.world_mut();
    // ComparePos: the squared move against 0.001
    w.get_mut::<crate::entity::Transform>(a.boat).unwrap().position.y -= 0.04;
    a.b.h.advance(Duration::from_millis(200));
    assert_eq!(on(&a), None, "OnDied: SetShouldTriggersParentSwimmers(false)");
}

/// The boat in deep water, the player swimming under the hull `aside` of its middle, parented; and where the hull was.
pub(super) fn swimming(aside: f32) -> (Aboard, rsf_physics::Vec3) {
    let mut a = finished();
    let w = a.b.h.sim.world_mut();
    w.resource_mut::<crate::world::WorldInfo>().height = crate::world::HeightMap::new(1000, 2, vec![16_219; 4]).unwrap();
    let deck = crate::entity::bounds::position(w, a.hull).unwrap();
    w.get_mut::<crate::entity::Transform>(a.boat).unwrap().position.y -= deck.y;
    crate::entity::colliders::move_colliders(w, a.boat);
    crate::entity::antihack::teleport(w, a.player, crate::math::Vec3::new(deck.x + aside, -1.3, deck.z + aside));
    a.b.h.advance(Duration::from_millis(200));
    assert_eq!(crate::parent::of(a.b.h.sim.world(), a.player).map(|p| p.entity), Some(a.boat));
    (a, deck)
}

/// accept-boats-v6 r1#98094, #98095: the step that ends the overlap and the teleport share a frame; the step comes first.
#[test]
fn a_frames_physics_exit_comes_before_its_teleport() {
    super::harness::steam_clients();
    let (mut a, deck) = swimming(1.2);
    make_admin(&mut a.b);
    let w = a.b.h.sim.world_mut();
    let mut local = crate::parent::of(w, a.player).unwrap().local;
    local.x += 1.6 * local.x.signum();
    let to = crate::parent::set_local(w, a.player, local).unwrap();
    w.get_mut::<crate::entity::Transform>(a.player).unwrap().position = to.into();
    crate::entity::colliders::move_colliders(w, a.player);
    let line = format!("global.teleportpos {},-1.3,{}", deck.x + 20.0, deck.z);
    a.b.h.now += Duration::from_millis(70);
    a.b.h.send(1, rsf_net::Payload::encode(&rsf_net::ConsoleCommandC2S(line)).unwrap());
    let w = a.b.h.sim.world();
    let at = crate::entity::bounds::world_frame(w, a.player).0;
    assert!((at.x - deck.x - 20.0).abs() < 0.1, "teleported: {at:?}");
    assert_eq!(crate::parent::of(w, a.player).map(|p| p.entity), Some(a.boat), "DelayedExit's second");
}

/// accept-boats-v6 r1#98094-99934: out of the trigger a moment before a teleport, the swimmer stays the boat's until
/// DelayedExit's second is over (`ForceUpdateTriggers` asks only `triggers`, which the physics exit left).
#[test]
fn a_teleport_does_not_cut_a_delayed_exit_short() {
    super::harness::steam_clients();
    let (mut a, deck) = swimming(1.2);
    let on = |a: &Aboard| crate::parent::of(a.b.h.sim.world(), a.player).map(|p| p.entity);

    // 1.6 m further off the hull: a physics exit
    let w = a.b.h.sim.world_mut();
    let mut local = crate::parent::of(w, a.player).unwrap().local;
    local.x += 1.6 * local.x.signum();
    crate::parent::set_local(w, a.player, local).unwrap();
    for _ in 0..4 {
        a.b.h.advance(Duration::from_millis(70));
    }
    let inside = &a.b.h.sim.world().get::<crate::entity::player::Player>(a.player).unwrap().parent_triggers.inside;
    let at = crate::entity::bounds::world_frame(a.b.h.sim.world(), a.player).0;
    assert!(!inside.is_empty() && inside.iter().all(|c| c.left.is_some()), "waiting: {inside:?} at {at:?}, {:?}", on(&a));

    make_admin(&mut a.b);
    let line = format!("global.teleportpos {},-1.3,{}", deck.x + 20.0, deck.z);
    a.b.h.send(1, rsf_net::Payload::encode(&rsf_net::ConsoleCommandC2S(line)).unwrap());
    let at = crate::entity::bounds::world_frame(a.b.h.sim.world(), a.player).0;
    assert!((at.x - deck.x - 20.0).abs() < 0.1, "teleported: {at:?}");
    assert_eq!(on(&a), Some(a.boat), "still waiting");
    for _ in 0..12 {
        a.b.h.advance(Duration::from_millis(100));
    }
    assert_eq!(on(&a), None);
}

/// The `SetInheritedVelocity`s a player gets `metres` off the boat at vanilla's pinned push, then 30 m off at the leave's zero.
fn pushes(metres: f32) -> usize {
    let mut a = finished();
    let at = crate::entity::bounds::position(a.b.h.sim.world(), a.boat).unwrap();
    let w = a.b.h.sim.world_mut();
    let userid = w.get::<crate::entity::player::Player>(a.player).unwrap().userid.to_string();
    let push = |t: f64, y: f32| {
        let args: Vec<u8> = [0.0, y, 0.0].into_iter().flat_map(f32::to_le_bytes).chain([0; 8]).collect();
        serde_json::json!({ "t": t, "args": args.iter().map(|x| format!("{x:02x}")).collect::<String>() })
    };
    let mut pins = crate::gather::pins::SpawnPins::default();
    pins.vehicles.vehicle_pushes = serde_json::from_value(serde_json::json!({ userid: [push(0.05, -10.0), push(0.25, 0.0)] })).unwrap();
    w.insert_resource(pins);
    w.insert_resource(crate::populate::pinned::Delayed::default());
    crate::populate::pinned::start_clock(w);
    let name = w.resource::<crate::truth::StringPool>().get("SetInheritedVelocity");
    let mut sent = 0;
    for x in [metres, 30.0] {
        crate::entity::antihack::teleport(a.b.h.sim.world_mut(), a.player, crate::math::Vec3::new(at.x + x, at.y, at.z));
        for _ in 0..2 {
            let out = a.b.h.advance(Duration::from_millis(80));
            sent += packets(&out, 1).iter().filter(|p| matches!(p, rsf_net::Packet::RpcMessage(r) if r.name_id == name)).count();
        }
    }
    sent
}

/// TriggerPlayerForce.OnEntityLeave: accept-boats-v5 at 61.9 s, a swimmer teleported from under the boat.
#[test]
fn a_pushed_player_gets_the_leaves_zero_where_it_went() {
    assert_eq!(pushes(5.0), 2);
    assert_eq!(pushes(30.0), 0, "never in the trigger");
}

/// accept-boats-v3 at 182.4 s: the box of a player so turned clears the station it is teleported onto.
#[test]
fn a_carried_player_turns_with_the_boat_and_stays_turned_once_let_off() {
    let mut a = finished();
    let w = a.b.h.sim.world_mut();
    let deck = crate::entity::bounds::position(w, a.hull).unwrap();
    crate::entity::antihack::teleport(w, a.player, crate::math::Vec3::new(deck.x + 1.2, deck.y, deck.z + 1.2));
    assert_eq!(crate::parent::of(w, a.player).map(|p| p.entity), Some(a.boat));
    let turned = |w: &bevy_ecs::prelude::World| crate::entity::bounds::rotation_of(w, a.player).rotate(rsf_physics::v3(0.0, 0.0, 1.0));
    assert!(turned(w).z > 0.999);
    w.get_mut::<crate::entity::Transform>(a.boat).unwrap().rotation.y += 60.0;
    let f = turned(w);
    assert!((f.x - 0.866).abs() < 0.001 && (f.z - 0.5).abs() < 0.001, "{f:?}");
    crate::parent::set_parent(w, a.player, None);
    assert!((turned(w).x - 0.866).abs() < 0.001, "worldPositionStays");
    crate::parent::set_parent(w, a.player, Some(a.boat));
    w.get_mut::<crate::entity::player::Player>(a.player).unwrap().tick_view_angles.y += 10.0;
    crate::entity::body_facing::finalize_view(w, a.player, 0.0);
    assert!(turned(w).z > 0.999, "ServerFinalizePlayers: Quaternion.identity");
}

/// accept-boats-v4 #73: the bounds of a player teleported onto the station touch it, the player's own capsule does not.
#[test]
fn a_boat_kills_who_it_lets_go_only_in_what_the_player_itself_is_stuck_in() {
    let lives = |off: rsf_physics::Vec3| {
        let mut a = finished();
        let w = a.b.h.sim.world_mut();
        let deck = crate::entity::bounds::position(w, a.hull).unwrap();
        crate::entity::antihack::teleport(w, a.player, crate::math::Vec3::new(deck.x + 1.2, deck.y, deck.z + 1.2));
        assert_eq!(crate::parent::of(w, a.player).map(|p| p.entity), Some(a.boat));
        let to = rsf_physics::v3(deck.x + 30.0, deck.y, deck.z + 30.0);
        w.resource::<crate::physics::Physics>().world.add_dynamic(rsf_physics::Collider {
            geom: rsf_physics::Geom::Sphere { center: to + off, radius: 0.02 },
            layer: 8,
            owner: ctx::net_id(w, a.station),
            px: None,
        });
        crate::entity::antihack::teleport(w, a.player, to.into());
        assert_eq!(crate::parent::of(w, a.player), None);
        w.get::<crate::entity::player::Player>(a.player).unwrap().lifestate == crate::entity::player::life::ALIVE
    };
    assert!(!lives(rsf_physics::v3(0.0, 0.6, 0.0)), "IsClipping, no dismount position: KillPlayerDelayed");
    assert!(lives(rsf_physics::v3(0.47, 1.7, 0.47)), "doExpensivePlayerClippingChecks: TestNoClipping at the TriggerPoint");
}

#[test]
fn the_mounted_player_steers_and_a_power_down_resets_it() {
    let mut a = finished();
    assert!(a.turn(85.0).is_empty(), "not at the wheel");
    let w = a.b.h.sim.world_mut();
    assert_eq!(steering::of(w, a.boat), 0.0);
    let at = crate::entity::bounds::position(w, a.wheel).unwrap();
    crate::vehicle::mount::mount_player(w, a.player, a.wheel, at.into());
    assert_eq!(a.turn(85.0), [85.0]);
    assert_eq!(steering::of(a.b.h.sim.world(), a.boat), -0.5, "RemapValClamped(85, -170, 170, 1, -1)");
    crate::vehicle::player_boat_edit::power_down(a.b.h.sim.world_mut(), a.boat);
    assert_eq!(steering::of(a.b.h.sim.world(), a.boat), 0.0);
    assert_eq!(crate::entity::sync_vars::bytes(a.b.h.sim.world(), a.wheel), Some(&[0u8; 4][..]));
}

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

struct Aboard {
    b: Builder,
    boat: Entity,
    hull: Entity,
    wheel: Entity,
    sail: Entity,
    player: Entity,
}

/// The finished boat, its sail up again, the player beside it.
fn finished() -> Aboard {
    let (mut b, station) = lab(true);
    let player = crate::admin::active_players(b.h.sim.world_mut())[0];
    place(&mut b, SPOT);
    let hull = b.spawned(HULL)[0].1;
    let wheel = deploy(&mut b, WHEEL, -0.5, 90.0);
    let sail = deploy(&mut b, SAIL, 0.5, 0.0);
    call(&mut b, station, "BoatBuildingStation.FinishBuilding");
    let boat = b.spawned(BOAT)[0].1;
    b.h.advance(Duration::from_secs(4));
    Aboard { b, boat, hull, wheel, sail, player }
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

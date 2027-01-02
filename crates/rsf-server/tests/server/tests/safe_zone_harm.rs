//! Hits in, into and out of a safe zone: player A swings its rock at player B, 1 m beside it.

use bevy_ecs::prelude::Entity;
use rsf_net::Packet;

use super::damage_fixture::{Fight, player};
use super::harness::packets;
use super::scheduled_death_effects::sphere_zone;
use crate::combat::state::mark_hostile_for_player;
use crate::math::Vec3;
use crate::net::NetCommand;
use crate::truth::StringPool;

/// Who of the two stands in the safe zone.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum In {
    Nobody,
    A,
    B,
    Both,
}

/// The one float of each `rpc` to `conn`.
pub(super) fn told(f: &Fight, out: &[NetCommand], conn: u64, rpc: &str) -> Vec<f32> {
    let name = f.h.sim.world().resource::<StringPool>().get(rpc);
    packets(out, conn)
        .into_iter()
        .filter_map(|p| match p {
            Packet::RpcMessage(r) if r.name_id == name => Some(f32::from_le_bytes(r.args[..4].try_into().unwrap())),
            _ => None,
        })
        .collect()
}

pub(super) fn zone(f: &mut Fight, who: In) {
    let at = f.a_pos;
    let (x, radius) = match who {
        In::Nobody => (100.0, 10.0),
        In::A => (-10.0, 10.2),
        In::B => (11.0, 10.2),
        In::Both => (0.0, 10.0),
    };
    f.h.sim.world_mut().insert_resource(sphere_zone(Vec3::new(at.x + x, at.y, at.z), radius));
    for _ in 0..5 {
        f.wait(0.1);
    }
    let inside = |e: Entity| crate::world::safe_zone_trigger::in_safe_zone(f.h.sim.world(), e);
    let [a, b] = [1, 2].map(|c| inside(player(&f.h, c)));
    assert_eq!([a, b], [matches!(who, In::A | In::Both), matches!(who, In::B | In::Both)], "{who:?}");
}

/// What A's swing takes from B, and the longest hostility A is told of.
fn swing(who: In, b_hostile: bool) -> (f32, f32) {
    let mut f = Fight::new();
    zone(&mut f, who);
    let b = f.b();
    if b_hostile {
        mark_hostile_for_player(f.h.sim.world_mut(), b, 60.0);
    }
    let before = f.b_health();
    let spine = f.h.sim.world().resource::<StringPool>().get("spine2");
    let out = f.swing(spine, 1.2);
    let hostile = told(&f, &out, 1, "SetHostileLength").into_iter().fold(0.0, f32::max);
    println!("{who:?}, B hostile {b_hostile}: {} damage, A hostile for {hostile} s", before - f.b_health());
    (before - f.b_health(), hostile)
}

#[test]
fn nobody_hurts_a_peaceful_player_in_a_safe_zone() {
    let (open, hostile) = swing(In::Nobody, false);
    assert!(open > 0.0 && hostile == 60.0, "outside one it hurts: {open}, hostile for {hostile} s");
    assert_eq!(swing(In::B, false), (0.0, 300.0));
    assert_eq!(swing(In::B, true), (open, 300.0), "a hostile one is hurt from outside");
}

#[test]
fn a_player_in_a_safe_zone_hurts_nobody() {
    assert_eq!(swing(In::A, false), (0.0, 300.0));
    assert_eq!(swing(In::Both, true), (0.0, 300.0), "not even a hostile player");
}

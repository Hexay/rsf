//! A replayed player turret's trigger holds who vanilla recorded, not who stands in ours' (`autoturret::replay::recorded_contents`).

use std::time::Duration;

use bevy_ecs::prelude::*;
use rsf_io::kind::Kind;
use rsf_net::Packet;
use serde_json::json;

use super::harness::packets;
use super::turret_rc::setup;
use crate::clocks::sentry::trigger::{ENTER, HELD};
use crate::entity::antihack::teleport;
use crate::entity::player::PLAYER_RANGE;
use crate::entity::visibility::VisibilityGrid;
use crate::entity::{Networkable, Transform};
use crate::gather::pins::SpawnPins;
use crate::io::{IoState, node_id};
use crate::math::Vec3;
use crate::net::NetCommand;
use crate::world::WorldInfo;

fn aims(out: &[NetCommand], turret: u64) -> usize {
    packets(out, 1).iter().filter(|p| matches!(p, Packet::RpcMessage(r) if r.entity == turret && r.args.len() == 12)).count()
}

/// The turret's recorded tick from `aim` towards +x and its `SendAimDir` run, both now.
fn one_send(w: &World, turret: u64, aim: [f32; 3]) -> SpawnPins {
    let tt = crate::determinism::start::time(w).to_bits();
    let bits = |v: [f32; 3]| v.map(f32::to_bits);
    let mut pins = SpawnPins::default();
    pins.clocks.recorded = true;
    pins.clocks.turret = serde_json::from_value(json!({turret.to_string(): [
        {"tt": tt, "dt": 0.2f32.to_bits(), "aim0": bits(aim), "target0": bits([1.0, 0.0, 0.0])}, {"tt": tt}]}))
    .unwrap();
    pins
}

/// `lastSentAimDir` starts at Vector3.forward, not at the loaded aim: a turret at rest tells the first who watches it.
#[test]
fn a_resting_turrets_first_recorded_send_goes_out() {
    let (mut h, _, turret, _) = setup();
    let id = h.sim.world().get::<Networkable>(turret).unwrap().id.0;
    let pins = one_send(h.sim.world(), id, [1.0, 0.0, 0.0]);
    let w = h.sim.world_mut();
    // a monument's turret: a player's has the player as its target here and always sends
    w.entity_mut(turret).remove::<crate::autoturret::Brain>();
    w.insert_resource(pins);
    assert_eq!(aims(&h.advance(Duration::from_millis(50)), id), 1);
}

/// The player leaves the turret's group and comes back to where `entry` says: how many recorded aims reach him in the frame he enters.
fn aims_on_arrival(entry: impl Fn(&World, Vec3, u32) -> Vec3) -> usize {
    let (mut h, player, turret, _) = setup();
    let home = h.sim.world().get::<Transform>(player).unwrap().position;
    let id = h.sim.world().get::<Networkable>(turret).unwrap().id.0;
    let aims = |out: &[NetCommand]| aims(out, id);
    let recorded = |w: &mut World| w.insert_resource(one_send(w, id, [0.0, 0.0, 1.0]));
    recorded(h.sim.world_mut());
    assert_eq!(aims(&h.advance(Duration::from_millis(50))), 1, "beside it");
    teleport(h.sim.world_mut(), player, Vec3::new(home.x + 1500.0, home.y, home.z));
    // a teleported player's group follows 5 s later
    (0..120).for_each(|_| drop(h.advance(Duration::from_millis(50))));
    recorded(h.sim.world_mut());
    assert_eq!(aims(&h.advance(Duration::from_millis(50))), 0, "nobody there");
    let group = h.sim.world().get::<Networkable>(turret).unwrap().group.unwrap();
    let back = entry(h.sim.world(), home, group);
    teleport(h.sim.world_mut(), player, back);
    let entered = |out: &[NetCommand]| packets(out, 1).iter().any(|p| matches!(p, Packet::GroupEnter(g) if g.0 == group));
    let came = (0..120).find_map(|_| {
        recorded(h.sim.world_mut());
        Some(h.advance(Duration::from_millis(50))).filter(|out| entered(out))
    });
    aims(&came.expect("the player is back in the group"))
}

/// A far group is entered by BasePlayer.UpdateSubscriptions, in Update: before InvokeHandler's LateUpdate sends the aim.
#[test]
fn a_recorded_aim_reaches_a_player_whose_subscription_pass_entered_the_group() {
    let far_only = |w: &World, home: Vec3, group: u32| {
        let (grid, land) = (w.resource::<VisibilityGrid>(), &w.resource::<WorldInfo>().height);
        let at = |dx: u16| Vec3::new(home.x + f32::from(dx), home.y, home.z);
        let seen_from = |p: Vec3| grid.group_id(p, land.height(p.x, p.z), PLAYER_RANGE);
        (0..1500u16)
            .step_by(8)
            .map(at)
            .find(|&p| grid.visible_from_far(seen_from(p)).contains(&group) && !grid.visible_from_near(seen_from(p)).contains(&group))
            .expect("a cell that sees the turret from afar only")
    };
    assert_eq!(aims_on_arrival(far_only), 1);
}

/// A near group is entered by the player's own UpdateNetworkGroup invoke, queued behind the turret's: InvokeHandler sends the aim first.
#[test]
fn a_recorded_aim_misses_a_player_whose_group_invoke_entered_the_group() {
    assert_eq!(aims_on_arrival(|_, home, _| home), 0);
}

#[test]
fn a_player_turret_wakes_when_vanillas_player_entered() {
    let (mut h, player, turret, _) = setup();
    let w = h.sim.world_mut();
    let id = |e| w.get::<Networkable>(e).unwrap().id.0;
    let (key, who) = (id(turret).to_string(), id(player));
    let now = crate::determinism::start::time(w);
    let read = |at: f32, state: &str, rts: &[u64]| json!({"t": 0.0, "tt": (now + at).to_bits(), "state": state, "rts": rts});
    let mut pins = SpawnPins::default();
    pins.clocks.real_read = serde_json::from_value(json!({key.as_str(): [read(0.0, HELD, &[0, 0, 0, 0]), read(0.25, ENTER, &[who])]})).unwrap();
    w.insert_resource(pins);
    let dirty = |h: &super::harness::Harness| {
        let w = h.sim.world();
        match &w.resource::<IoState>().io.nodes[&node_id(w, turret).unwrap()].kind {
            Kind::AutoTurret(t) => t.auth_dirty,
            k => panic!("{k:?}"),
        }
    };
    h.advance(Duration::from_millis(150));
    assert!(!dirty(&h), "the mark found it clean, though the player stands beside it");
    h.advance(Duration::from_millis(200));
    assert!(dirty(&h), "the entry sets authDirty; an offline turret scans nothing");
}

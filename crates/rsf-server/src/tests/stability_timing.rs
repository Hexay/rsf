//! When stability changes land: the per-frame check and surroundings queues
//! (ServerBuildingManager.Cycle), strikes, the convars, the network form and EntityDestroy(Gib),
//! and a save's restored blocks.

use rsf_net::{DestroyMode, Packet};
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{
    BaseEntity, BaseNetworkable, Entity as ProtoEntity, StabilityEntity as ProtoStability,
};

use super::harness::*;
use super::stability::{Base, content, madd};
use crate::entity::{NetId, NetIndex};
use crate::math::Vec3;
use crate::stability::fixture::{FOUNDATION, WALL};
use crate::stability::{Stability, StabilityQueues};
use crate::world::sav::{SAVE_PROTOCOL, SavFile};

/// Two walls on a foundation, settled.
fn tower(b: &mut Base) -> (bevy_ecs::prelude::Entity, [bevy_ecs::prelude::Entity; 2]) {
    let f = b.foundation();
    let w1 = b.south(0);
    b.step();
    let w2 = b.south(1);
    b.step();
    (f, [w1, w2])
}

#[test]
fn a_placed_block_is_checked_in_the_frame_it_spawns() {
    let mut b = Base::new();
    let f = b.foundation();
    let w = b.south(0);
    assert_eq!(b.h.sim.world().resource::<StabilityQueues>().check_len(), 2);
    b.step();
    assert_eq!(b.stability(f), Some((1.0, 1)));
    assert_eq!(b.stability(w), Some((madd(0.0, 1.0, 0.7), 2)));
    let q = b.h.sim.world().resource::<StabilityQueues>();
    assert_eq!((q.check_len(), q.surroundings_len()), (0, 0));
}

#[test]
fn removing_the_foundation_strikes_the_wall_that_frame_and_drops_the_tower_the_next() {
    let mut b = Base::new();
    let (f, [w1, w2]) = tower(&mut b);
    b.kill(f);
    // Frame F: the surroundings job finds w1 unsupported (strike 1) and queues w1 and w2.
    b.step();
    let s1 = b.h.sim.world().get::<Stability>(w1).unwrap().clone();
    assert_eq!(
        (
            s1.cached_stability,
            s1.cached_distance_from_ground,
            s1.strikes
        ),
        (0.0, i32::MAX, 1)
    );
    assert_eq!(
        b.stability(w2).unwrap().0,
        madd(0.0, madd(0.0, 1.0, 0.7), 0.7)
    );
    // Frame F+1: re-queued checks run in the same pass until both struck out.
    b.step();
    assert!(!b.alive(w1) && !b.alive(w2));
}

#[test]
fn collapses_reach_subscribers_as_entity_destroy_gib_lowest_block_first() {
    let mut b = Base::with_player();
    let (f, [w1, w2]) = tower(&mut b);
    let (i1, i2) = (b.id(w1), b.id(w2));
    b.kill(f);
    b.step();
    let out = b.step();
    let destroys: Vec<(u64, DestroyMode)> = packets(&out, 1)
        .into_iter()
        .filter_map(|p| match p {
            Packet::EntityDestroy(d) => Some((d.id, d.mode)),
            _ => None,
        })
        .collect();
    let (gib, none) = (DestroyMode::GIB, DestroyMode::NONE);
    assert_eq!(destroys, vec![(i1, gib), (i1, none), (i2, gib), (i2, none)]);
}

#[test]
fn stability_strikes_zero_kills_at_the_first_unsupported_check() {
    let mut b = Base::with(|c| c.stability.strikes = 0);
    let (f, [w1, w2]) = tower(&mut b);
    b.kill(f);
    b.step();
    // w1 dies in the surroundings job; its own bounds job runs in the same pass and kills w2.
    assert!(!b.alive(w1) && !b.alive(w2));
}

#[test]
fn server_stability_off_runs_no_checks_and_nothing_falls() {
    let mut b = Base::with(|c| c.stability.enabled = false);
    let (f, [w1, w2]) = tower(&mut b);
    assert_eq!(b.stability(w1), Some((0.0, i32::MAX)));
    b.kill(f);
    for _ in 0..3 {
        b.step();
    }
    assert!(b.alive(w1) && b.alive(w2));
}

#[test]
fn the_snapshot_carries_stability_and_a_change_is_sent_on_the_next_network_run() {
    let mut b = Base::with_player();
    b.foundation();
    let w = b.south(0);
    let id = b.id(w);
    b.step();
    let out = b.h.advance_updates();
    let sent = packets(&out, 1).into_iter().rev().find_map(|p| match p {
        Packet::Entities(e)
            if e.entity
                .base_networkable
                .as_ref()
                .is_some_and(|n| n.uid.0 == id) =>
        {
            e.entity.stability_entity.clone()
        }
        _ => None,
    });
    let s = sent.expect("an update of the wall");
    assert_eq!(
        (s.stability, s.distance_from_ground),
        (madd(0.0, 1.0, 0.7), 2)
    );
}

#[test]
fn convars_parse_from_the_command_line() {
    let args = [
        "+rsf.map",
        "x.map",
        "+server.stability",
        "0",
        "+stability.strikes",
        "3",
    ]
    .map(String::from);
    let cfg = crate::config::ServerConfig::from_args(args).unwrap();
    assert!(!cfg.stability.enabled);
    assert_eq!(cfg.stability.strikes, 3);
    assert_eq!(cfg.stability.collapse, 0.05);
    assert!(
        crate::config::ServerConfig::from_args(
            ["+rsf.map", "x", "+stability.nope", "1"].map(String::from)
        )
        .is_err()
    );
}

fn record(uid: u64, prefab: u32, pos: Vec3, yaw: f32, saved: (f32, i32)) -> ProtoEntity {
    ProtoEntity {
        base_networkable: Some(Box::new(BaseNetworkable {
            uid: NetworkableId(uid),
            group: 0,
            prefab_id: prefab,
        })),
        base_entity: Some(Box::new(BaseEntity {
            pos: pos.proto(),
            rot: Vec3::new(0.0, yaw, 0.0).proto(),
            ..Default::default()
        })),
        stability_entity: Some(Box::new(ProtoStability {
            stability: saved.0,
            distance_from_ground: saved.1,
        })),
        ..Default::default()
    }
}

#[test]
fn a_saved_base_keeps_its_stability_relinks_after_load_and_still_collapses() {
    let o = Vec3::new(10.0, 5.0, 10.0);
    let wall_at = Vec3::new(o.x, o.y, o.z - 1.5);
    let entities = vec![
        record(5000, FOUNDATION, o, 0.0, (1.0, 1)),
        record(5001, WALL, wall_at, 90.0, (0.7, 2)),
        record(5002, WALL, Vec3::new(o.x, o.y + 6.0, o.z), 0.0, (0.0, 0)),
    ];
    let mut c = content();
    c.save = Some(SavFile {
        protocol: SAVE_PROTOCOL,
        entities,
        ..Default::default()
    });
    let mut b = Base {
        h: Harness::with_content(|_| {}, c),
        origin: o,
    };
    let at = |b: &Base, uid| b.h.sim.world().resource::<NetIndex>().0[&NetId(uid)];
    let (f, w, stray) = (at(&b, 5000), at(&b, 5001), at(&b, 5002));
    assert_eq!(
        b.stability(w),
        Some((0.7, 2)),
        "StabilityEntity.Load, no check after a load"
    );
    assert_eq!(
        b.stability(stray),
        Some((0.0, i32::MAX)),
        "non-positive values reset"
    );
    assert_eq!(
        b.links_between(w, f),
        1,
        "SaveRestore.InitializeEntityLinks"
    );
    assert!(
        b.h.sim
            .world()
            .get::<Stability>(w)
            .unwrap()
            .supports
            .is_some()
    );
    assert!(
        b.alive(stray),
        "a loaded block is not re-checked until something wakes it"
    );
    b.kill(f);
    b.step();
    b.step();
    assert!(!b.alive(w));
}

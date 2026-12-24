//! An agent put at a recorded pose stands still there. Needs vanilla's libRustNative and the det
//! start navmesh (as lives.rs); without them it checks nothing.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use rsf_ai::agent::tick::Frame;
use rsf_ai::agent::{Agent, Params};
use rsf_ai::math::{self, V3};
use rsf_nav::NavMesh;

const LIB: &str = "/srv/agents/work/rust-builds/26139947/RustDedicated_Data/Plugins/libRustNative.so";
const NAV: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../out/nav/ai3c-start-26139947.navmesh");
const FRAME: Frame = Frame { dt: 0.021057, smooth_dt: 0.021057, time: 14.0 };

/// The agent on a navmesh spot and another spot a few metres off.
fn agent() -> Option<(NavMesh, Agent, V3)> {
    if !std::path::Path::new(LIB).exists() || !std::path::Path::new(NAV).exists() {
        println!("no libRustNative/navmesh: not checked");
        return None;
    }
    let nav = NavMesh::load(LIB.as_ref(), NAV.as_ref(), 1).unwrap();
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/ai-lives/basic.jsonl")).unwrap();
    let born = rsf_ai::life::by_entity(&text).into_values().flatten().find_map(|r| r.pre_v3("Owner.transform.position"));
    let p = Params { agent_type_radius: 0.5, update_position: true, ..Default::default() };
    let mut a = Agent::new(&nav, p, born.expect("a recorded birth"), [0.0, 0.0, 0.0, 1.0]);
    let at = a.next;
    let off = (0..8).find_map(|k| {
        let (s, c) = (k as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
        let to = a.sample(&nav, math::add(at, [4.0 * c, 0.0, 4.0 * s]), 1.0)?;
        (math::magnitude(math::sub(to, at)) > 2.0).then_some(to)
    });
    let off = off.expect("walkable ground 4 m off");
    Some((nav, a, off))
}

#[test]
fn a_placed_agent_is_at_rest() {
    let Some((nav, mut a, to)) = agent() else { return };
    a.place(&nav, to);
    a.tick(&nav, FRAME);
    assert!(math::magnitude(math::sub(a.next, to)) < 0.5);
    assert_eq!(a.speed, 0.0);
}

/// `RustNavMeshAgent.Warp` keeps `previousPositionNS`: the jump counts as the frame's movement.
#[test]
fn a_warped_agent_takes_the_jump_for_speed() {
    let Some((nav, mut a, to)) = agent() else { return };
    a.warp(&nav, to);
    a.tick(&nav, FRAME);
    assert!(a.speed > 1.0, "{}", a.speed);
}

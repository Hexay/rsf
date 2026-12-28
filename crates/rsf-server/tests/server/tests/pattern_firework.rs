//! `PatternFirework`'s designer RPCs on a wooden box retyped as one.

use rsf_proto::Message;
use rsf_proto::generated::protobuf::{PatternFirework, PatternFireworkDesign, PatternFireworkStar};
use rsf_proto::generated::unityengine::{Color, Vector2};
use serde_json::json;

use super::base_fixture::*;
use super::base_harness::*;
use super::base_lock::deploy_lock;
use super::building::id_of;
use super::building_harness::*;
use super::harness::tick_with;
use super::loot_refused::retype;
use super::privilege::cupboard;
use crate::truth::base_fields::BaseFields;
use crate::truth::{Prefabs, StringPool};

const SET_DESIGN: u32 = 3_850_129_568;
const SET_FUSE: u32 = 2_132_764_204;
const START_DESIGNER: u32 = 2_760_408_151;

/// A mortar of `max_stars` next to the player, on a foundation with a code-locked cupboard or none.
fn mortar(max_stars: i32, locked_cupboard: bool) -> (Builder, u64) {
    let (mut b, f) = base(1.5, 0.0, 50);
    b.h.sim.world_mut().resource_mut::<StringPool>().insert("OpenDesigner", 0x7100_0011);
    if locked_cupboard {
        let (tc, _) = cupboard(&mut b, &f);
        let lock = deploy_lock(&mut b, "lock.code", CODE_LOCK, tc);
        let mut code = string_arg("1234");
        code.push(0);
        rpc(&mut b, id_of(&lock), crate::base::code_lock::RPC_CHANGE_CODE, code);
    }
    retype(&mut b, &["PatternFirework", "MortarFirework", "RepeatingFirework", "BaseFirework"]);
    let mut prefabs = b.h.sim.world_mut().resource_mut::<Prefabs>();
    let p = prefabs.get_mut(WOODBOX).unwrap();
    p.fields.base = BaseFields::parse(&json!({"MaxStars": max_stars}), &p.chain);
    let offset = if locked_cupboard { rsf_physics::v3(-1.0, 0.0, 1.0) } else { origin_offset() };
    let (bx, _) = deploy(&mut b, &f, "box.wooden", WOODBOX, offset);
    (b, id_of(&bx))
}

fn design(stars: usize) -> Vec<u8> {
    let star = PatternFireworkStar { position: Vector2 { x: -2.0, y: 0.5 }, color: Color { r: 3.0, g: -1.0, b: 0.25, a: 0.0 } };
    PatternFireworkDesign { stars: vec![star; stars], edited_by: 99 }.to_bytes().unwrap()
}

fn state(ps: &[rsf_net::Packet], id: u64) -> Option<PatternFirework> {
    last_of(ps, id)?.pattern_firework.map(|p| *p)
}

fn set_design(b: &mut Builder, conn: u64, id: u64, stars: usize) -> Option<PatternFirework> {
    let ps = rpc_from(b, conn, id, SET_DESIGN, design(stars));
    state(&ps, id)
}

#[test]
fn a_design_is_clamped_and_signed_by_its_editor() {
    let (mut b, id) = mortar(35, false);
    let saved = set_design(&mut b, 1, id, 35).expect("an update");
    assert_eq!(saved.shell_fuse_length, 1, "medium");
    let d = saved.design.unwrap();
    assert_eq!((d.stars.len(), d.edited_by), (35, 7));
    let s = &d.stars[34];
    assert_eq!((s.position.x, s.position.y), (-1.0, 0.5));
    assert_eq!((s.color.r, s.color.g, s.color.b, s.color.a), (1.0, 0.0, 0.25, 1.0));
}

/// clocks2-warp-s13 action 31: vanilla's eye was still at the crawl offset 0.28 s after `RecoverFromWounded`.
#[test]
fn a_recovered_crawler_keeps_its_low_eye_until_it_turns() {
    use crate::entity::bounds::eyes_position;
    use crate::entity::player::Player;
    let (mut b, id) = mortar(35, false);
    let p = b.player();
    let stood = eyes_position(b.h.sim.world(), p);
    let mut stream = rsf_net::TickStream::default();
    let mut turn = |b: &mut Builder, yaw: f32| {
        let at = b.h.sim.world().get::<crate::entity::Transform>(p).unwrap().position;
        b.h.send(1, tick_with(&mut stream, at, crate::math::Vec3::new(0.0, yaw, 0.0), 0));
        advance(b, 200);
    };
    let wound = |b: &mut Builder, on: bool| b.h.sim.world_mut().get_mut::<Player>(p).unwrap().set(crate::combat::wounded::WOUNDED, on);
    let low = |b: &Builder| {
        let d = eyes_position(b.h.sim.world(), p) - stood;
        ((d.y + 1.15).abs() < 1e-4, (d.z - 0.175).abs() < 1e-4)
    };
    wound(&mut b, true);
    assert_eq!(low(&b), (false, false), "not before the next NetworkUpdate");
    turn(&mut b, 20.0);
    assert_eq!(low(&b), (true, true));
    wound(&mut b, false);
    let from_below = rpc(&mut b, id, SET_FUSE, 0i32.to_le_bytes().to_vec());
    assert!(state(&from_below, id).is_some(), "the box is seen from below too");
    assert_eq!(low(&b), (true, true), "recovered, not turned yet");
    turn(&mut b, 40.0);
    assert_eq!(eyes_position(b.h.sim.world(), p), stood);
}

#[test]
fn stars_past_the_prefabs_maximum_are_cut() {
    let (mut b, id) = mortar(3, false);
    assert_eq!(set_design(&mut b, 1, id, 5).unwrap().design.unwrap().stars.len(), 3);
}

#[test]
fn a_design_over_the_repeated_limit_is_an_rpc_error() {
    let (mut b, id) = mortar(35, false);
    let m = rsf_net::RpcMessage { entity: id, name_id: SET_DESIGN, args: design(36) };
    let mut out = b.h.send(1, rsf_net::Payload::encode(&m).unwrap());
    out.extend(b.h.advance(std::time::Duration::from_millis(200)));
    let why = super::harness::kicked(&out, 1).expect("kicked");
    assert!(why.contains("ServerSetFireworkDesign"), "{why}");
}

#[test]
fn the_fuse_length_is_clamped() {
    let (mut b, id) = mortar(35, false);
    let mut fuse = |v: i32| {
        let ps = rpc(&mut b, id, SET_FUSE, v.to_le_bytes().to_vec());
        state(&ps, id).unwrap().shell_fuse_length
    };
    assert_eq!([fuse(7), fuse(-1), fuse(1)], [2, 0, 1]);
}

#[test]
fn a_locked_cupboard_refuses_whoever_may_not_open_it() {
    let (mut b, id) = mortar(35, true);
    let opened = |ps: &[rsf_net::Packet], b: &Builder| !rpcs(ps, b, "OpenDesigner").is_empty();
    let ps = rpc(&mut b, id, START_DESIGNER, Vec::new());
    assert!(opened(&ps, &b), "its owner");
    let at = b.h.sim.world().get::<crate::entity::Transform>(b.player()).unwrap().position;
    second_player(&mut b, at);
    let ps = rpc_from(&mut b, 2, id, START_DESIGNER, Vec::new());
    assert!(!opened(&ps, &b));
    assert!(set_design(&mut b, 2, id, 1).is_none());
    assert!(set_design(&mut b, 1, id, 1).is_some());
}

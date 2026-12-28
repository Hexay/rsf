//! Joining a waiting player's rock-paper-scissors: the prompt, the hands, the result, the calling off.

use std::time::Duration;

use rsf_net::Packet;

use super::damage_fixture::player;
use super::gestures::{CANCELLED, NOBODY, RPS, STARTED, Stage, both, heard};
use super::harness::packets;
use super::metabolism_fixture::rpc;
use crate::entity::player_flags::pf::WAITING_FOR_GESTURE_INTERACTION;
use crate::entity::{Networkable, Transform};
use crate::math::Vec3;
use crate::net::NetCommand;
use crate::notify::gesture_rps::{REQUEST_JOIN_GESTURE, SELECTED_RPS_OPTION};

const PROMPT: u32 = 7_100_203;
const CALLED_OFF: u32 = 7_100_204;
const RESULT: u32 = 7_100_205;
const FRAME: Duration = Duration::from_millis(20);
/// Both players' `Client_RemoteCancelledGesture`, heard by both.
const BOTH_ENDED: fn() -> [Vec<u32>; 2] = || [vec![0, 0], vec![0, 0]];

/// `(name, first i32, second i32)` of the game's RPCs a player got; -1 for a missing argument.
fn game(out: &[NetCommand], conn: u64) -> Vec<(u32, i32, i32)> {
    let int = |a: &[u8], i: usize| a.get(i..i + 4).map_or(-1, |b| i32::from_le_bytes(b.try_into().unwrap()));
    let of = |p| match p {
        Packet::RpcMessage(r) if (PROMPT..=RESULT).contains(&r.name_id) => Some((r.name_id, int(&r.args, 0), int(&r.args, 4))),
        _ => None,
    };
    packets(out, conn).into_iter().filter_map(of).collect()
}

fn id(s: &Stage, conn: u64) -> u64 {
    s.0.sim.world().get::<Networkable>(player(&s.0, conn)).unwrap().id.0
}

/// Player 1 waits with rock-paper-scissors; player 2, 1 m away, asks to join as `uid` (None: its own).
fn joined(uid: Option<u64>) -> (Stage, Vec<NetCommand>) {
    let mut s = Stage::new();
    let mut pool = s.0.sim.world_mut().resource_mut::<crate::truth::StringPool>();
    for (name, id) in [("PromptToPickRPSHand", PROMPT), ("CancelRPSGame", CALLED_OFF), ("OnRPSResult", RESULT)] {
        pool.insert(name, id);
    }
    apart(&mut s, 1.0);
    s.start(RPS);
    let uid = uid.unwrap_or_else(|| id(&s, 2));
    let host = id(&s, 1);
    let out = s.0.send(2, rpc(host, REQUEST_JOIN_GESTURE, uid.to_le_bytes().to_vec()));
    (s, out)
}

fn apart(s: &mut Stage, d: f32) {
    let [host, guest] = [1, 2].map(|c| player(&s.0, c));
    let w = s.0.sim.world_mut();
    let at = w.get::<Transform>(host).unwrap().position;
    w.get_mut::<Transform>(guest).unwrap().position = Vec3::new(at.x, at.y, at.z + d);
}

fn pick(s: &mut Stage, conn: u64, hand: i32) -> Vec<NetCommand> {
    let own = id(s, conn);
    let mut out = s.0.send(conn, rpc(own, SELECTED_RPS_OPTION, hand.to_le_bytes().to_vec()));
    out.extend(s.0.advance(FRAME));
    out
}

#[test]
fn joining_asks_both_for_a_hand() {
    let (mut s, out) = joined(None);
    assert_eq!(heard(&out, STARTED), both(RPS), "the guest starts it too");
    let prompt = vec![(PROMPT, 10f32.to_bits().cast_signed(), -1)];
    assert_eq!([game(&out, 1), game(&out, 2)], [prompt.clone(), prompt]);
    assert!(!s.me().has(WAITING_FOR_GESTURE_INTERACTION));
}

#[test]
fn nobody_joins_under_another_id_or_from_afar() {
    let (mut s, out) = joined(Some(1));
    assert_eq!((game(&out, 1), s.me().has(WAITING_FOR_GESTURE_INTERACTION)), (vec![], true));
    let mut s = Stage::new();
    apart(&mut s, 9.0);
    s.start(RPS);
    let (host, guest) = (id(&s, 1), id(&s, 2));
    s.0.send(2, rpc(host, REQUEST_JOIN_GESTURE, guest.to_le_bytes().to_vec()));
    assert!(s.me().has(WAITING_FOR_GESTURE_INTERACTION));
}

/// The host's result, then the guest's, to everyone near; both gestures end 5 s later, 2.5 s after a draw.
#[test]
fn both_hands_give_each_player_their_result_and_end_the_gestures() {
    const WIN: i32 = 0;
    const LOSS: i32 = 1;
    const DRAW: i32 = 2;
    for (mine, theirs, host, guest, ms) in [(0, 2, WIN, LOSS, 5000), (1, 2, LOSS, WIN, 5000), (2, 2, DRAW, DRAW, 2500)] {
        let (mut s, _) = joined(None);
        assert_eq!(game(&pick(&mut s, 1, mine), 1), vec![], "one hand");
        let out = pick(&mut s, 2, theirs);
        let result = vec![(RESULT, host, mine), (RESULT, guest, theirs)];
        assert_eq!([game(&out, 1), game(&out, 2)], [result.clone(), result]);
        assert_eq!(heard(&s.0.advance(Duration::from_millis(ms - 100)), CANCELLED), NOBODY);
        assert_eq!(heard(&s.0.advance(Duration::from_millis(100)), CANCELLED), BOTH_ENDED());
    }
}

#[test]
fn a_game_is_called_off_after_ten_seconds_or_past_five_metres() {
    let off = || vec![(CALLED_OFF, -1, -1)];
    let (mut s, _) = joined(None);
    assert_eq!(game(&s.0.advance(Duration::from_millis(9900)), 1), vec![]);
    let out = s.0.advance(Duration::from_millis(200));
    assert_eq!([game(&out, 1), game(&out, 2)], [off(), off()]);
    assert_eq!(heard(&out, CANCELLED), BOTH_ENDED());
    assert_eq!(game(&s.0.advance(FRAME), 1), vec![], "once");
    let (mut s, _) = joined(None);
    apart(&mut s, 9.0);
    assert_eq!(game(&s.0.advance(FRAME), 1), off());
}

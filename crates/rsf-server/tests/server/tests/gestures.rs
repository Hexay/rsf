//! Gestures through `Server_StartGesture` / `Server_CancelGesture`: who hears them, what refuses them, what
//! ends them; and `global.sleep`.

use std::sync::Arc;
use std::time::Duration;

use rsf_net::{ConsoleCommandC2S, Packet, Payload};
use rsf_proto::generated::protobuf::Entity as ProtoEntity;
use serde_json::{Value, json};

use super::damage_fixture::player;
use super::gun_mods::{GLASSES, GUN, harness};
use super::harness::*;
use super::metabolism_fixture::{give, rpc};
use super::saved::{entities, uid};
use crate::combat::wounded::WOUNDED;
use crate::entity::save::{SaveInfo, save};
use crate::entity::{NetworkDirty, Networkable};
use crate::entity::inventory::{PlayerInventory, update_active_item};
use crate::entity::player::{Player, flags};
use crate::entity::player::model_flags::{self, DUCKED};
use crate::entity::player_flags::pf::WAITING_FOR_GESTURE_INTERACTION;
use crate::item::container_flags::IS_LOCKED;
use crate::net::NetCommand;
use crate::notify::gesture::{SERVER_CANCEL_GESTURE, SERVER_START_GESTURE};
use crate::truth::Prefabs;
use crate::truth::scriptables::Scriptables;

pub(super) const STARTED: u32 = 7_100_201;
pub(super) const CANCELLED: u32 = 7_100_202;

const NOD: u32 = 1;
const HANDS_UP: u32 = 2;
const STAND_LOOP: u32 = 3;
const HIDDEN: u32 = 4;
const BOUGHT: u32 = 5;
const SCENE: u32 = 6;
const FULL_BODY: u32 = 7;
const TOGETHER: u32 = 8;
pub(super) const RPS: u32 = 9;

fn config(id: u32, changes: &Value) -> Value {
    let mut g = json!({
        "gestureId": id, "convarName": format!("g{id}"), "duration": 3.0, "animationType": "OneShot",
        "gestureType": "Player", "actionType": "None", "playerModelLayer": "UpperBody", "hideInWheel": false,
        "canDuckDuringGesture": false, "hasMultiplayerInteraction": false, "forceUnlock": true,
        "dlcItem": null, "inventoryItem": null
    });
    for (k, v) in changes.as_object().unwrap() {
        g[k] = v.clone();
    }
    g
}

fn scriptables() -> Scriptables {
    let all = [
        (NOD, json!({})),
        (HANDS_UP, json!({"animationType": "Loop", "actionType": "Surrender", "canDuckDuringGesture": true})),
        (STAND_LOOP, json!({"animationType": "Loop"})),
        (HIDDEN, json!({"hideInWheel": true})),
        (BOUGHT, json!({"forceUnlock": false, "inventoryItem": "SteamInventoryItem:x"})),
        (SCENE, json!({"forceUnlock": false, "gestureType": "Cinematic"})),
        (FULL_BODY, json!({"playerModelLayer": "FullBody"})),
        (TOGETHER, json!({"animationType": "Loop", "hasMultiplayerInteraction": true})),
        (RPS, json!({"convarName": "rps", "animationType": "Loop", "hasMultiplayerInteraction": true,
            "actionType": "RockPaperScissors", "canDuckDuringGesture": true})),
    ];
    let mut o = json!({});
    let mut refs = Vec::new();
    for (id, changes) in &all {
        let key = format!("GestureConfig:{id}");
        o[&key] = config(*id, changes);
        refs.push(key);
    }
    o["GestureCollection:GestureCollection"] = json!({ "AllGestures": refs });
    Scriptables::from_json(&o.to_string()).unwrap()
}

pub(super) struct Stage(pub(super) Harness);

impl Stage {
    pub(super) fn new() -> Self {
        steam_clients();
        let mut h = harness();
        let w = h.sim.world_mut();
        let mut pool = w.resource_mut::<crate::truth::StringPool>();
        pool.insert("Client_StartGesture", STARTED);
        pool.insert("Client_RemoteCancelledGesture", CANCELLED);
        w.resource_mut::<Prefabs>().scriptables = Arc::new(scriptables());
        Self(h)
    }

    fn call(&mut self, id: u32, args: Vec<u8>) -> Vec<NetCommand> {
        let net = self.0.sim.world().get::<Networkable>(player(&self.0, 1)).unwrap().id.0;
        self.0.send(1, rpc(net, id, args))
    }

    /// What players 1 and 2 hear of player 1 starting `id`, 2.1 s after anything before: CallsPerSecond(1)
    /// blends in the previous second's count.
    pub(super) fn start(&mut self, id: u32) -> [Vec<u32>; 2] {
        self.0.advance(Duration::from_millis(2100));
        heard(&self.call(SERVER_START_GESTURE, id.to_le_bytes().to_vec()), STARTED)
    }

    pub(super) fn me(&mut self) -> bevy_ecs::world::Mut<'_, Player> {
        let p = player(&self.0, 1);
        self.0.sim.world_mut().get_mut::<Player>(p).unwrap()
    }

    fn locked(&self) -> Vec<bool> {
        let inv = self.0.sim.world().get::<PlayerInventory>(player(&self.0, 1)).unwrap();
        inv.containers.0.iter().map(|c| c.flags & IS_LOCKED != 0).collect()
    }

    fn frame(&mut self) -> [Vec<u32>; 2] {
        heard(&self.0.advance(Duration::from_millis(20)), CANCELLED)
    }
}

/// The `name` RPCs each player got: their gesture id, 0 without one.
pub(super) fn heard(out: &[NetCommand], name: u32) -> [Vec<u32>; 2] {
    [1, 2].map(|conn| {
        let ids = packets(out, conn).into_iter().filter_map(|p| match p {
            Packet::RpcMessage(r) if r.name_id == name => Some(r.args.first_chunk().map_or(0, |a| u32::from_le_bytes(*a))),
            _ => None,
        });
        ids.collect()
    })
}

pub(super) fn both(id: u32) -> [Vec<u32>; 2] {
    [vec![id], vec![id]]
}

pub(super) const NOBODY: [Vec<u32>; 2] = [Vec::new(), Vec::new()];

#[test]
fn a_one_shot_is_heard_by_all_and_blocks_the_next_until_it_ends() {
    let mut s = Stage::new();
    assert_eq!(s.start(NOD), both(NOD));
    assert_eq!(s.start(NOD), NOBODY, "2.1 s into a 3 s gesture");
    assert_eq!(s.start(NOD), both(NOD), "4.2 s after the first");
}

#[test]
fn a_start_without_a_whole_id_kicks_unless_blocked() {
    let mut s = Stage::new();
    assert_eq!(s.start(NOD), both(NOD));
    s.0.advance(Duration::from_millis(1100));
    let blocked = s.call(SERVER_START_GESTURE, vec![1, 0, 0]);
    assert_eq!(kicked(&blocked, 1), None);

    let mut s = Stage::new();
    s.0.advance(Duration::from_millis(2100));
    let out = s.call(SERVER_START_GESTURE, vec![1, 0, 0]);
    assert_eq!(kicked(&out, 1).as_deref(), Some("RPC Error in Server_StartGesture"));
}

#[test]
fn cancelling_is_heard_and_frees_the_player() {
    let mut s = Stage::new();
    assert_eq!(s.start(NOD), both(NOD));
    let out = s.call(SERVER_CANCEL_GESTURE, Vec::new());
    assert_eq!(heard(&out, CANCELLED), both(0));
    assert_eq!(s.start(NOD), both(NOD));
}

#[test]
fn surrendering_locks_the_inventory_until_cancelled() {
    let mut s = Stage::new();
    assert_eq!(s.start(HANDS_UP), both(HANDS_UP));
    assert_eq!(s.locked(), [true; 3]);
    s.0.advance(Duration::from_secs(5));
    assert_eq!(s.start(NOD), NOBODY, "a loop goes on");
    s.me().model_state.flags |= DUCKED;
    assert_eq!(s.frame(), NOBODY, "surrendering allows ducking");
    s.call(SERVER_CANCEL_GESTURE, Vec::new());
    assert_eq!(s.locked(), [false; 3]);
}

/// `loopingGesture` in the newest snapshot players 1 and 2 have of player 1, and in the disk's.
fn looping(s: &mut Stage) -> [Option<u32>; 3] {
    let p = player(&s.0, 1);
    let id = s.0.sim.world().get::<Networkable>(p).unwrap().id.0;
    s.0.sim.world_mut().entity_mut(p).insert(NetworkDirty);
    let out = s.0.advance_updates();
    let of = |m: &ProtoEntity| m.base_player.as_ref().unwrap().looping_gesture;
    let sent = |conn| entities(&packets(&out, conn)).iter().rev().find(|m| uid(m) == id).map(of);
    [sent(1), sent(2), save(s.0.sim.world(), p, SaveInfo::disk(1.0, 1)).as_ref().map(of)]
}

#[test]
fn snapshots_name_the_loop_a_player_is_in() {
    let mut s = Stage::new();
    s.start(NOD);
    assert_eq!(looping(&mut s), [Some(0); 3], "a one-shot");
    s.0.advance(Duration::from_secs(3));
    s.start(HANDS_UP);
    assert_eq!(looping(&mut s), [Some(HANDS_UP), Some(HANDS_UP), Some(0)]);
    s.call(SERVER_CANCEL_GESTURE, Vec::new());
    assert_eq!(looping(&mut s), [Some(0); 3], "cancelled");
}

#[test]
fn a_loop_ends_when_its_player_ducks_or_is_wounded() {
    let mut s = Stage::new();
    s.start(STAND_LOOP);
    assert_eq!(s.frame(), NOBODY);
    s.me().model_state.flags |= DUCKED;
    assert_eq!(s.frame(), both(0));
    assert_eq!(s.frame(), NOBODY, "once");
    s.me().model_state.flags &= !DUCKED;
    s.start(HANDS_UP);
    s.me().set(WOUNDED, true);
    assert_eq!(s.frame(), both(0));
    assert_eq!(s.start(NOD), NOBODY, "wounded");
}

#[test]
fn a_loop_outlasts_falling_asleep_until_the_model_state_sleeps() {
    let mut s = Stage::new();
    s.start(HANDS_UP);
    s.me().set(flags::SLEEPING, true);
    assert_eq!(s.frame(), NOBODY, "no tick of an awake player has set `modelState.sleeping`");
    s.me().model_state.flags |= model_flags::SLEEPING;
    assert_eq!(s.frame(), both(0));
}

#[test]
fn hidden_unowned_and_unknown_gestures_are_refused() {
    let mut s = Stage::new();
    for id in [HIDDEN, BOUGHT, SCENE, 999] {
        assert_eq!(s.start(id), NOBODY, "{id}");
    }
    s.me().set(flags::IS_ADMIN, true);
    assert_eq!(s.start(SCENE), both(SCENE), "an admin owns the cinematic ones");
    assert_eq!(s.start(NOD), both(NOD), "a cinematic one does not block");
}

#[test]
fn a_full_body_gesture_needs_standing() {
    let mut s = Stage::new();
    s.me().model_state.flags |= DUCKED;
    assert_eq!(s.start(FULL_BODY), NOBODY);
    s.me().model_state.flags &= !DUCKED;
    assert_eq!(s.start(FULL_BODY), both(FULL_BODY));
}

#[test]
fn an_interactive_gesture_waits_for_a_partner() {
    let mut s = Stage::new();
    s.start(TOGETHER);
    assert!(s.me().has(WAITING_FOR_GESTURE_INTERACTION));
    s.call(SERVER_CANCEL_GESTURE, Vec::new());
    assert!(!s.me().has(WAITING_FOR_GESTURE_INTERACTION));
}

#[test]
fn taking_an_item_in_hand_or_dying_ends_a_gesture() {
    let mut s = Stage::new();
    let (gun, _) = give(&mut s.0, 1, GUN, 1);
    let (glasses, _) = give(&mut s.0, 1, GLASSES, 1);
    let p = player(&s.0, 1);
    update_active_item(s.0.sim.world_mut(), p, gun);
    s.start(NOD);
    update_active_item(s.0.sim.world_mut(), p, glasses);
    assert_eq!(s.frame(), both(0));
    s.start(NOD);
    crate::combat::wounded::die(s.0.sim.world_mut(), p, None);
    assert_eq!(s.frame(), both(0));
}

#[test]
fn an_admin_can_put_themselves_to_sleep() {
    let mut s = Stage::new();
    let sleep = |s: &mut Stage| {
        s.0.send(1, ConsoleCommandC2S("global.sleep".into()).encode().unwrap());
        s.me().has(flags::SLEEPING)
    };
    assert!(!sleep(&mut s), "not an admin");
    let conn = crate::conn::connection_mut(s.0.sim.world_mut(), crate::net::ConnId(1));
    conn.unwrap().auth_level = 1;
    assert!(sleep(&mut s));
}

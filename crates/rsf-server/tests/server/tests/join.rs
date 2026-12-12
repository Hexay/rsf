//! Ready → SpawnNewPlayer (dead in Limbo → PlayerInit → Respawn) → subscriptions → EnterGame,
//! in the order of the real client's vanilla join (out/tap/25675327-realclient), and what
//! another player sees.

use rsf_net::Packet;
use rsf_proto::generated::protobuf::Entity;

use super::harness::*;
use crate::entity::player::{PLAYER_PREFAB, Player, flags, life};
use crate::entity::rpc::{
    CLIENT_SET_PET_PREFAB_ID, FINISH_LOADING, FORCE_VIEW_ANGLES_TO, ON_RESPAWN_INFORMATION,
    RECEIVE_FOG_OF_WAR_IMAGES, START_LOADING, UPDATE_RICH_PRESENCE_STATE,
};
use crate::entity::visibility::{GLOBAL_GROUP, LIMBO_GROUP, MAIN_ISLAND_GROUP, VisibilityGrid};
use crate::math::Vec3;
use crate::world::WorldInfo;

fn entities(ps: &[Packet]) -> Vec<(u32, Entity)> {
    ps.iter()
        .filter_map(|p| match p {
            Packet::Entities(e) => Some((e.num, e.entity.clone())),
            _ => None,
        })
        .collect()
}

fn own(ps: &[Packet]) -> Vec<Entity> {
    entities(ps)
        .into_iter()
        .filter(|(_, e)| e.base_networkable.as_ref().is_some_and(|b| b.uid.0 == A_ID))
        .map(|(_, e)| e)
        .collect()
}

fn pos(e: &Entity) -> Vec3 {
    Vec3::from_proto(&e.base_entity.as_ref().unwrap().pos)
}

fn player_flags(e: &Entity) -> i32 {
    e.base_player.as_ref().unwrap().player_flags
}

fn group_enters(ps: &[Packet]) -> Vec<u32> {
    ps.iter()
        .filter_map(|p| match p {
            Packet::GroupEnter(g) => Some(g.0),
            _ => None,
        })
        .collect()
}

#[test]
fn join_sends_vanilla_order() {
    let mut h = Harness::new();
    let mut out = h.join(1, 76561198000000001);
    out.extend(h.advance_updates());
    let ps = packets(&out, 1);
    let n = names(&ps);
    let all = |s: &str| {
        n.iter()
            .enumerate()
            .filter(|(_, x)| *x == s)
            .map(|(i, _)| i)
            .collect::<Vec<_>>()
    };
    let own_name = format!("Entities:{A_ID}");
    let rpc = |id: u32| format!("RPC:{id}");
    assert_eq!(
        n[..4],
        [
            "RequestUserInformation",
            "Approved",
            "GroupEnter",
            "GroupEnter"
        ]
    );
    assert_eq!(
        group_enters(&ps)[..2],
        [LIMBO_GROUP, GLOBAL_GROUP],
        "StartSubscriber in Limbo"
    );
    let snaps = all(&own_name);
    let loads = all(&rpc(START_LOADING));
    assert_eq!(snaps[0], 4, "PlayerInit's snapshot of the dead player");
    assert_eq!(
        n[5], "Entities:1025",
        "net_global: the harness asks for global networking"
    );
    assert_eq!(loads[0], 6);
    let change = all("GroupChange")[0];
    assert!(change > loads[0] && n[loads[0] + 1..change].iter().all(|x| x == "GroupEnter"));
    assert_eq!(
        n[change + 1..change + 3],
        ["GroupChange", "GroupChange"],
        "GiveDefaultItems: rock and torch parented into the player's cell (vanilla: GroupChange x3)"
    );
    assert_eq!(
        snaps[1],
        change + 3,
        "RespawnAt's SendNetworkUpdateImmediate"
    );
    assert_eq!(loads[1], change + 4, "RespawnAt's StartLoading");
    assert_eq!(n[loads[1] + 1], rpc(ON_RESPAWN_INFORMATION));
    assert_eq!(n[loads[1] + 2], "ConsoleReplicatedVars");
    assert_eq!(
        n[loads[1] + 3..loads[1] + 5],
        ["GroupLeave", "GroupDestroy"],
        "Limbo dropped"
    );
    let finish = all(&rpc(FINISH_LOADING))[0];
    let enter: Vec<String> = [RECEIVE_FOG_OF_WAR_IMAGES, CLIENT_SET_PET_PREFAB_ID, FORCE_VIEW_ANGLES_TO]
        .map(rpc)
        .to_vec();
    assert_eq!(n[finish + 1..finish + 4], enter, "EnterGame order");
    // EnterGame runs at the player's update (end of a frame), the presence on the Network run.
    assert!(all(&rpc(UPDATE_RICH_PRESENCE_STATE))[0] > finish + 3, "then the presence");

    let ents = entities(&ps);
    // A queued snapshot of an entity with a valid network cache goes unordered.
    let nums: Vec<u32> = ents.iter().map(|(n, _)| *n).filter(|&n| n != rsf_net::UNORDERED).collect();
    assert_eq!(
        nums,
        (1..=nums.len() as u32).collect::<Vec<_>>(),
        "ordered counter"
    );
    let snaps = own(&ps);
    let (dead, alive, last) = (&snaps[0], &snaps[1], snaps.last().unwrap());
    assert_eq!(dead.base_combat.as_ref().unwrap().state, life::DEAD);
    assert_eq!(
        player_flags(dead),
        flags::CONNECTED | flags::RECEIVING_SNAPSHOT,
        "vanilla 264"
    );
    assert_eq!(dead.base_networkable.as_ref().unwrap().group, LIMBO_GROUP);
    assert!(dead.created_this_frame && alive.created_this_frame);
    let want = flags::CONNECTED | flags::RECEIVING_SNAPSHOT | flags::SLEEPING | flags::SERVER_FALL;
    assert_eq!(player_flags(alive), want, "vanilla 262424");
    assert_eq!(
        alive
            .base_player
            .as_ref()
            .unwrap()
            .model_state
            .as_ref()
            .unwrap()
            .flags,
        12
    );
    assert_eq!(
        player_flags(last),
        flags::CONNECTED | flags::SLEEPING,
        "vanilla 272 after EnterGame"
    );
    assert!(!last.created_this_frame);
}

#[test]
fn view_angles_and_presence_rpc_args() {
    let mut h = Harness::new();
    let mut out = h.join(1, 7);
    out.extend(h.advance(NET));
    let rpcs: Vec<_> = packets(&out, 1)
        .into_iter()
        .filter_map(|p| match p {
            Packet::RpcMessage(r) => Some(r),
            _ => None,
        })
        .collect();
    let (yaw, native) = {
        let w = h.sim.world();
        let e = w.resource::<crate::entity::groups::SubscriberIndex>().0[&crate::net::ConnId(1)];
        let p = w.get::<Player>(e).unwrap();
        (p.transform_yaw.to_radians(), p.transform_forward())
    };
    let fwd = rpcs
        .iter()
        .find(|r| r.name_id == FORCE_VIEW_ANGLES_TO)
        .unwrap();
    let want: Vec<u8> = [native.x, native.y, native.z]
        .iter()
        .flat_map(|f| f.to_le_bytes())
        .collect();
    assert_eq!(fwd.args, want, "transform.forward of the spawn rotation (Unity's native quaternion rotate)");
    // the native rotate is ulps off the analytic yaw-only forward, never more
    assert!((native.x - yaw.sin()).abs() < 1e-6 && native.y == 0.0 && (native.z - yaw.cos()).abs() < 1e-6);
    let presence = rpcs
        .iter()
        .filter(|r| r.name_id == UPDATE_RICH_PRESENCE_STATE)
        .count();
    assert_eq!(presence, 1, "once per life while the category is unchanged");
    let p = rpcs
        .iter()
        .find(|r| r.name_id == UPDATE_RICH_PRESENCE_STATE)
        .unwrap();
    assert_eq!(p.args, [1, 0, 0, 0], "wilderness");
}

#[test]
fn server_fall_lands_with_one_position_update() {
    let mut h = Harness::new();
    let mut out = h.join(1, 7);
    out.extend(h.advance(NET));
    out.extend(h.advance(NET));
    let positions = packets(&out, 1)
        .iter()
        .filter(|p| matches!(p, Packet::EntityPosition(e) if e.id == A_ID))
        .count();
    assert_eq!(positions, 1);
}

#[test]
fn owner_snapshot_has_owner_fields() {
    let mut h = Harness::new();
    let ps = packets(&h.join(1, 76561198000000001), 1);
    let e = &own(&ps)[1];
    let bn = e.base_networkable.as_ref().unwrap();
    assert_eq!((bn.uid.0, bn.prefab_id), (A_ID, PLAYER_PREFAB));
    let bp = e.base_player.as_ref().unwrap();
    assert_eq!(bp.userid, 76561198000000001);
    assert_eq!(bp.name.as_deref(), Some("player76561198000000001"));
    assert!(bp.metabolism.is_some() && bp.modifiers.is_some());
    let inv = bp.inventory.as_ref().unwrap();
    assert!(inv.inv_main.is_some() && inv.inv_belt.is_some() && inv.inv_wear.is_some());
    assert_eq!(
        inv.inv_main.as_ref().unwrap().uid.0,
        A_ID + 1,
        "containers follow the player id"
    );
    assert_eq!(e.base_combat.as_ref().unwrap().state, life::ALIVE);
}

#[test]
fn spawn_stands_on_the_terrain_in_its_grid_cell() {
    let mut h = Harness::new();
    let ps = packets(&h.join(1, 5), 1);
    let e = &own(&ps)[1];
    let p = pos(e);
    let w = h.sim.world();
    let ground = w.resource::<WorldInfo>().height.height(p.x, p.z);
    assert!(
        (p.y - ground).abs() < 1e-3 && p.y > 1.0,
        "on dry land: {p:?} vs {ground}"
    );
    let grid = w.resource::<VisibilityGrid>();
    let group = grid.group_id(p, ground, crate::entity::player::PLAYER_RANGE);
    assert_eq!(e.base_networkable.as_ref().unwrap().group, group);
    assert_eq!(
        group_enters(&ps)[2],
        group,
        "out of Limbo: its own group first"
    );
}

#[test]
fn subscriptions_cover_the_far_radius() {
    let mut h = Harness::new();
    let ps = packets(&h.join(1, 5), 1);
    let entered = group_enters(&ps);
    let own = entered[2];
    let want = h
        .sim
        .world()
        .resource::<VisibilityGrid>()
        .visible_from_far(own);
    assert_eq!(entered[3], MAIN_ISLAND_GROUP);
    let mut got: Vec<u32> = entered.into_iter().filter(|&g| g != LIMBO_GROUP).collect();
    got.sort_unstable();
    let mut want_sorted = want.clone();
    want_sorted.sort_unstable();
    assert_eq!(got, want_sorted);
}

#[test]
fn players_see_each_other() {
    let mut h = Harness::new();
    h.join(1, 11);
    let out = h.join(2, 22);
    let to_a = entities(&packets(&out, 1));
    let b_seen_by_a = to_a
        .iter()
        .find(|(_, e)| e.base_player.as_ref().is_some_and(|p| p.userid == 22))
        .expect("A gets B's respawn update");
    let bp = b_seen_by_a.1.base_player.as_ref().unwrap();
    assert!(bp.metabolism.is_none(), "not the owner");
    assert!(bp.inventory.as_ref().unwrap().inv_main.is_none());
    assert_eq!(b_seen_by_a.1.base_combat.as_ref().unwrap().health, 100.0);
    assert!(
        to_a.iter().all(|(_, e)| e
            .base_combat
            .as_ref()
            .is_none_or(|c| c.state == life::ALIVE)),
        "B's dead Limbo body is never shown to A"
    );

    let to_b = entities(&packets(&out, 2));
    assert!(
        to_b.iter()
            .any(|(_, e)| e.base_player.as_ref().is_some_and(|p| p.userid == 11)),
        "B gets A through its group enter"
    );
}

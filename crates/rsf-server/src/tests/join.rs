//! Ready → spawn → PlayerInit → subscriptions → EnterGame, and what another player sees.

use rsf_net::Packet;
use rsf_proto::generated::protobuf::Entity;

use super::harness::*;
use crate::entity::player::{PLAYER_PREFAB, flags};
use crate::entity::rpc::{
    CLIENT_SET_PET_PREFAB_ID, FINISH_LOADING, FORCE_VIEW_ANGLES_TO, ON_RESPAWN_INFORMATION,
    RECEIVE_FOG_OF_WAR_IMAGES, START_LOADING,
};
use crate::entity::visibility::{GLOBAL_GROUP, MAIN_ISLAND_GROUP, VisibilityGrid};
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

fn pos(e: &Entity) -> Vec3 {
    Vec3::from_proto(&e.base_entity.as_ref().unwrap().pos)
}

#[test]
fn join_sends_vanilla_order() {
    let mut h = Harness::new();
    let mut out = h.join(1, 76561198000000001);
    out.extend(h.advance(NET));
    let ps = packets(&out, 1);
    let n = names(&ps);
    let at = |s: &str| {
        n.iter()
            .position(|x| x == s)
            .unwrap_or_else(|| panic!("{s} missing: {n:?}"))
    };
    let own = format!("Entities:{A_ID}");
    let own = own.as_str();
    let first_enter = at("GroupEnter");
    assert_eq!(n[..3], ["RequestUserInformation", "Approved", "GroupEnter"]);
    assert!(first_enter < at(own));
    assert_eq!(
        n[at(own) + 1],
        "Entities:1025",
        "net_global after the own snapshot"
    );
    assert_eq!(n[at(own) + 2], format!("RPC:{START_LOADING}"));
    assert_eq!(
        n[at(own) + 3],
        format!("RPC:{ON_RESPAWN_INFORMATION}"),
        "ClientReady: SendRespawnOptions"
    );
    assert_eq!(n[at(own) + 4], "ConsoleReplicatedVars");
    let finish = at(&format!("RPC:{FINISH_LOADING}"));
    let enter: Vec<String> = [
        RECEIVE_FOG_OF_WAR_IMAGES,
        CLIENT_SET_PET_PREFAB_ID,
        FORCE_VIEW_ANGLES_TO,
    ]
    .iter()
    .map(|id| format!("RPC:{id}"))
    .collect();
    assert_eq!(n[finish + 1..finish + 4], enter, "EnterGame order");
    assert_eq!(
        n.last().map(String::as_str),
        Some(own),
        "flag update after EnterGame, next run"
    );

    let ents = entities(&ps);
    let nums: Vec<u32> = ents.iter().map(|(n, _)| *n).collect();
    assert_eq!(
        nums,
        (1..=nums.len() as u32).collect::<Vec<_>>(),
        "ordered counter"
    );
    let (_, first) = &ents[0];
    let (_, last) = ents.last().unwrap();
    let bp = first.base_player.as_ref().unwrap();
    for f in [flags::RECEIVING_SNAPSHOT, flags::CONNECTED, flags::SLEEPING] {
        assert!(
            bp.player_flags & f != 0,
            "flag {f:#x} in {:#x}",
            bp.player_flags
        );
    }
    let lp = last.base_player.as_ref().unwrap();
    assert_eq!(lp.player_flags & flags::RECEIVING_SNAPSHOT, 0);
}

#[test]
fn owner_snapshot_has_owner_fields() {
    let mut h = Harness::new();
    let ps = packets(&h.join(1, 76561198000000001), 1);
    let (_, e) = &entities(&ps)[0];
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
    assert_eq!(e.base_combat.as_ref().unwrap().state, 0);
}

#[test]
fn spawn_stands_on_the_terrain_in_its_grid_cell() {
    let mut h = Harness::new();
    let ps = packets(&h.join(1, 5), 1);
    let (_, e) = &entities(&ps)[0];
    let p = pos(e);
    let w = h.sim.world().resource::<WorldInfo>();
    let ground = w.height.height(p.x, p.z);
    assert!(
        (p.y - ground).abs() < 1e-3 && p.y > 1.0,
        "on dry land: {p:?} vs {ground}"
    );
    let grid = h.sim.world().resource::<VisibilityGrid>();
    let group = grid.group_id(p, ground, crate::entity::player::PLAYER_RANGE);
    assert_eq!(e.base_networkable.as_ref().unwrap().group, group);
    let first_group = ps.iter().find_map(|p| match p {
        Packet::GroupEnter(g) => Some(g.0),
        _ => None,
    });
    assert_eq!(
        first_group,
        Some(group),
        "StartSubscriber enters its own group first"
    );
}

#[test]
fn subscriptions_cover_the_far_radius() {
    let mut h = Harness::new();
    let ps = packets(&h.join(1, 5), 1);
    let entered: Vec<u32> = ps
        .iter()
        .filter_map(|p| match p {
            Packet::GroupEnter(g) => Some(g.0),
            _ => None,
        })
        .collect();
    let own = entered[0];
    let want = h
        .sim
        .world()
        .resource::<VisibilityGrid>()
        .visible_from_far(own);
    assert_eq!(&entered[1..3], &[GLOBAL_GROUP, MAIN_ISLAND_GROUP]);
    let mut got = entered.clone();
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
        .expect("A gets B's spawn update");
    let bp = b_seen_by_a.1.base_player.as_ref().unwrap();
    assert!(bp.metabolism.is_none(), "not the owner");
    assert!(bp.inventory.as_ref().unwrap().inv_main.is_none());
    assert_eq!(b_seen_by_a.1.base_combat.as_ref().unwrap().health, 100.0);

    let to_b = entities(&packets(&out, 2));
    assert!(
        to_b.iter()
            .any(|(_, e)| e.base_player.as_ref().is_some_and(|p| p.userid == 11)),
        "B gets A through its group enter"
    );
}

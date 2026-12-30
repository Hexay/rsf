//! Teams (`teams`) through the client console.

use rsf_net::{ConsoleCommandC2S, NetReader, Packet, Payload, RpcMessage};
use rsf_proto::Limits;
use rsf_proto::generated::protobuf::{PlayerTeam, PlayerTeamTeamMember};

use super::harness::*;
use super::lock_code_secrets::{booted, find, loaded};
use crate::entity::save::{SaveInfo, save};
use crate::net::NetCommand;
use crate::notify::contacts::RELATIONSHIP_MANAGER_PREFAB;
use crate::truth::StringPool;

const A: u64 = 76561198000000011;
const B: u64 = 76561198000000012;
const INFO: u32 = 1;
const INVITE: u32 = 2;
const CLEAR: u32 = 3;

fn two_players() -> Harness {
    let mut h = Harness::with(|c| c.startup = vec![format!("moderatorid {A}")]);
    let mut pool = h.sim.world_mut().resource_mut::<StringPool>();
    pool.insert("CLIENT_ReceiveTeamInfo", INFO);
    pool.insert("CLIENT_PendingInvite", INVITE);
    pool.insert("CLIENT_ClearTeam", CLEAR);
    h.join(1, A);
    h.join(2, B);
    h
}

fn client(h: &mut Harness, conn: u64, line: &str) -> Vec<NetCommand> {
    h.send(conn, ConsoleCommandC2S(line.into()).encode().unwrap())
}

fn rpcs(out: &[NetCommand], conn: u64, name: u32) -> Vec<Vec<u8>> {
    packets(out, conn)
        .into_iter()
        .filter_map(|p| match p {
            Packet::RpcMessage(r) if r.name_id == name => Some(r.args),
            _ => None,
        })
        .collect()
}

/// (team id, leader, members) of each team info `conn` heard.
fn infos(out: &[NetCommand], conn: u64) -> Vec<(u64, u64, Vec<u64>)> {
    rpcs(out, conn, INFO)
        .iter()
        .map(|a| NetReader::new(a).proto::<PlayerTeam>(Limits::rpc()).unwrap())
        .map(|t| (t.team_id, t.team_leader, t.members.iter().map(|m| m.user_id).collect()))
        .collect()
}

#[test]
fn a_team_is_created_joined_by_invite_and_left() {
    let mut h = two_players();
    let out = client(&mut h, 1, "relationshipmanager.trycreateteam");
    assert_eq!(infos(&out, 1), [(1, A, vec![A])]);

    let out = client(&mut h, 1, &format!("relationshipmanager.sendofflineinvite {B}"));
    assert_eq!(rpcs(&out, 2, INVITE).len(), 1, "B hears the invite");

    let out = client(&mut h, 2, "relationshipmanager.acceptinvite 1");
    assert_eq!(infos(&out, 1), [(1, A, vec![A, B])]);
    assert_eq!(infos(&out, 2), [(1, A, vec![A, B])]);
    assert_eq!(rpcs(&out, 2, INVITE).len(), 1, "the pending invite cleared");

    let out = client(&mut h, 2, "relationshipmanager.leaveteam");
    assert_eq!(rpcs(&out, 2, CLEAR).len(), 2, "RemovePlayer's ClearTeam, then leaveteam's");
    assert_eq!(infos(&out, 1), [(1, A, vec![A])]);

    let out = client(&mut h, 1, "relationshipmanager.leaveteam");
    assert_eq!(rpcs(&out, 1, CLEAR).len(), 2);
    assert!(crate::teams::find(h.sim.world(), 1).is_none(), "the last member out disbands it");
}

/// The join key of each team info `conn` heard.
fn keys(out: &[NetCommand], conn: u64) -> Vec<Option<String>> {
    rpcs(out, conn, INFO).iter().map(|a| NetReader::new(a).proto::<PlayerTeam>(Limits::rpc()).unwrap().join_key).collect()
}

#[test]
fn only_a_reused_team_message_carries_the_empty_join_key() {
    let mut h = two_players();
    let out = client(&mut h, 1, "relationshipmanager.trycreateteam");
    assert_eq!(keys(&out, 1), [None], "the pool was empty");
    client(&mut h, 1, &format!("relationshipmanager.sendofflineinvite {B}"));
    let out = client(&mut h, 2, "relationshipmanager.acceptinvite 1");
    assert_eq!((keys(&out, 1), keys(&out, 2)), (vec![Some(String::new())], vec![Some(String::new())]));
}

/// Once the capture holds every run, a due time without one is a run vanilla cancelled.
#[test]
fn a_replayed_team_update_without_a_recorded_run_stays_off() {
    let heard = |recorded: bool| {
        let mut h = two_players();
        client(&mut h, 1, "relationshipmanager.trycreateteam");
        let w = h.sim.world_mut();
        let a = crate::teams::find_player(w, A).unwrap();
        let at = w.get::<crate::entity::Transform>(a).unwrap().position;
        h.wake(1, at);
        let w = h.sim.world_mut();
        assert!(!w.get::<crate::entity::player::Player>(a).unwrap().has(crate::entity::player::flags::SLEEPING));
        let mut pins = crate::gather::pins::SpawnPins::default();
        pins.teams = serde_json::from_value(serde_json::json!({ "team_runs_recorded": recorded, "team_updates_by_user": {} })).unwrap();
        w.insert_resource(pins);
        w.insert_resource(crate::populate::pinned::Delayed::default());
        crate::populate::pinned::start_clock(w);
        let out: Vec<NetCommand> = (0..140).flat_map(|_| h.advance(std::time::Duration::from_millis(100))).collect();
        infos(&out, 1).len()
    };
    assert!(heard(false) > 2, "the sends alone: a run may have gone unheard");
    assert_eq!(heard(true), 2, "DelayedTeamUpdate and the first run, 1 s after waking");
}

const MANAGER: [(u64, u32, &str); 1] = [(6105, RELATIONSHIP_MANAGER_PREFAB, "RelationshipManager")];
const TRY_CREATE_TEAM: u32 = 2_865_758_366;

fn saved_teams(h: &mut Harness) -> Vec<PlayerTeam> {
    let rm = find(h, MANAGER[0].0).unwrap();
    save(h.sim.world(), rm, SaveInfo::disk(1.0, 1)).unwrap().relationship_manager.unwrap().team_list
}

#[test]
fn a_team_made_since_the_start_survives_a_restart() {
    let mut h = loaded(&MANAGER, |_, e| e.relationship_manager = Some(Default::default()));
    h.join(1, A);
    h.join(2, B);
    h.send(1, RpcMessage { entity: MANAGER[0].0, name_id: TRY_CREATE_TEAM, args: Vec::new() }.encode().unwrap());
    client(&mut h, 1, &format!("relationshipmanager.sendofflineinvite {B}"));
    let before = saved_teams(&mut h);
    let member = PlayerTeamTeamMember { user_id: A, display_name: Some(format!("player{A}")), ..Default::default() };
    assert_eq!(before, [PlayerTeam { team_id: 1, team_leader: A, members: vec![member], invites: vec![B], ..Default::default() }]);

    let sav = crate::persist::write::to_bytes(h.sim.world()).0;
    let mut h = booted(&MANAGER, &sav);
    assert_eq!(saved_teams(&mut h), before, "saved again with nobody back");
    h.sim.world_mut().resource_mut::<StringPool>().insert("CLIENT_ReceiveTeamInfo", INFO);
    h.join(2, B);
    let out = client(&mut h, 2, "relationshipmanager.acceptinvite 1");
    assert_eq!(keys(&out, 2), [Some(String::new())], "the loaded team's message went back to the pool");
    let team = crate::teams::find(h.sim.world(), 1).unwrap();
    assert_eq!((team.leader, &team.members, team.invites.len()), (A, &vec![A, B], 0));
}

#[test]
fn a_team_survives_a_restart_on_a_world_the_server_made_itself() {
    let content = |sav: &[u8]| {
        let mut c = super::lock_code_secrets::content(&MANAGER, sav);
        let mut manager = c.truth.prefabs.get(RELATIONSHIP_MANAGER_PREFAB).unwrap().clone();
        manager.path = "assets/bundled/prefabs/system/server/relationship_manager.prefab".into();
        c.truth.prefabs = crate::truth::Prefabs::new([manager]);
        c
    };
    let mut h = Harness::with_content(|_| {}, content(&super::saved::sav_bytes(&[])));
    crate::determinism::important::create_important_entities(h.sim.world_mut());
    h.join(1, A);
    let w = h.sim.world_mut();
    let mut all = w.query::<&crate::entity::Networkable>();
    let id = all.iter(w).find(|n| n.prefab_id == RELATIONSHIP_MANAGER_PREFAB).unwrap().id.0;
    h.send(1, RpcMessage { entity: id, name_id: TRY_CREATE_TEAM, args: Vec::new() }.encode().unwrap());

    let sav = crate::persist::write::to_bytes(h.sim.world()).0;
    let h = Harness::with_content(|_| {}, content(&sav));
    let team = crate::teams::find(h.sim.world(), 1).expect("the team is back");
    assert_eq!((team.leader, &team.members), (A, &vec![A]));
}

#[test]
fn a_non_admin_cannot_create_a_team_and_a_teamless_join_is_cleared() {
    let mut h = two_players();
    let out = client(&mut h, 2, "relationshipmanager.trycreateteam");
    assert!(infos(&out, 2).is_empty());
    let mut h = Harness::with(|_| {});
    h.sim.world_mut().resource_mut::<StringPool>().insert("CLIENT_ClearTeam", CLEAR);
    let mut out = h.join(1, A);
    out.extend(h.advance(std::time::Duration::from_millis(1200)));
    assert_eq!(rpcs(&out, 1, CLEAR).len(), 1, "DelayedTeamUpdate of a teamless player: ClearTeam");
}

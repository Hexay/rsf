//! Clans (`clans`): the backend's rules on an in-memory database, and the RPC path through the
//! clan manager entity (results, rate limit, truncated payloads).

use rsf_net::{NetReader, Packet, Payload, RpcMessage};
use rsf_proto::Limits;
use rsf_proto::generated::protobuf::ClanActionResult;

use super::harness::*;
use crate::clans::backend::{Backend, Now};
use crate::clans::db::Db;
use crate::clans::model::Role;
use crate::clans::{ClanResult, validator};
use crate::entity::{NetIndex, Networkable, Transform};
use crate::net::NetCommand;
use crate::truth::StringPool;

use ClanResult::*;

const A: u64 = 76561198000000011;
const B: u64 = 76561198000000012;
const C: u64 = 76561198000000013;

fn at(ms: i64) -> Now {
    Now { ms, real: 0.0 }
}

fn backend() -> Backend {
    Backend::new(Db::memory(None).unwrap(), 100)
}

/// A founds "Wolves" (id 1); B is invited and joins.
fn two_member_clan() -> Backend {
    let mut b = backend();
    assert_eq!(b.create(A, "Wolves", at(1)).unwrap(), Ok(1));
    assert_eq!(b.invite(1, B, A, at(2)).unwrap(), Success);
    assert_eq!(b.accept_invite(1, B, at(3)).unwrap(), Success);
    b
}

#[test]
fn names_are_normalized_and_checked() {
    assert_eq!(validator::clan_name("  The   Wolves "), Ok("The Wolves".into()));
    assert_eq!(validator::clan_name("ab"), Err(InvalidTextTooShort));
    assert_eq!(validator::clan_name("   "), Err(InvalidTextEmpty));
    assert_eq!(validator::clan_name("wolves!"), Err(InvalidTextInvalidCharacters));
    assert_eq!(validator::clan_name(&"x".repeat(33)), Err(InvalidTextTooLong));
    assert_eq!(validator::motd("a\n\nb"), Ok("a\n\nb".into()));
    assert_eq!(validator::player_note("a\nb\nc\nd"), Ok("a\nb\nc d".into()), "three lines, then a space");
}

#[test]
fn each_statement_takes_vanillas_next_recorded_stamp() {
    let mut b = backend();
    let recorded = [(1.0, 1_000), (5.0, 5_003), (5.0, 5_004), (5.0, 5_006), (90.0, 90_000)];
    *b.db.stamps() = crate::clans::db::Stamps { recorded: Some(recorded.into()), time: 5.1 };
    assert_eq!(b.create(A, "Wolves", at(7)).unwrap(), Ok(1));
    let c = b.clan(1).unwrap();
    assert_eq!((c.data.created, c.members[0].joined), (5_003, 5_004), "the record of another call is left alone");
    assert_eq!(b.db.read_logs(1, 10).unwrap()[0].timestamp, 5_006);
    b.db.stamps().time = 20.0;
    assert_eq!(b.set_motd(1, "hi", A, at(8)).unwrap(), Success);
    assert_eq!(b.clan(1).unwrap().data.motd_timestamp, 8, "none recorded near: our own clock");
}

#[test]
fn a_clan_is_founded_with_leader_and_member_roles() {
    let mut b = backend();
    assert_eq!(b.create(A, "Wolves", at(5)).unwrap(), Ok(1));
    let c = b.clan(1).unwrap();
    let roles: Vec<(i32, i32, &str)> = c.roles.iter().map(|r| (r.role_id, r.rank, r.name.as_str())).collect();
    assert_eq!(roles, [(1, 1, "Leader"), (2, 2, "Member")]);
    assert_eq!(c.members.len(), 1);
    assert_eq!((c.data.creator, c.data.created), (A, 5));
    assert_eq!(b.create(B, "WOLVES", at(6)).unwrap(), Err(DuplicateName), "names compare case-folded");
    assert_eq!(b.create(A, "Bears", at(7)).unwrap(), Err(AlreadyInAClan));
    assert_eq!(b.create(B, "Bears", at(8)).unwrap(), Ok(2), "the rolled-back insert used no id");
    assert_eq!(b.events.membership, [(A, 1), (B, 2)]);
}

#[test]
fn a_replayed_clan_keeps_the_last_seen_of_its_last_refresh() {
    let mut b = two_member_clan();
    b.update_last_seen(1, A, at(50)).unwrap();
    b.refresh_if_stale(1, Now { ms: 60, real: 100.0 }).unwrap();
    let seen = |b: &Backend| b.clan(1).unwrap().members.iter().map(|m| m.last_seen).collect::<Vec<_>>();
    assert_eq!(seen(&b), [50, 3]);
    b.restore_last_seen(1, &[(A, 1), (B, 9)].into(), at(60)).unwrap();
    assert_eq!(seen(&b), [1, 3], "never later than the database's");
    b.restore_last_seen(2, &[(C, 1)].into(), at(60)).unwrap();
    assert_eq!(b.create(C, "Bears", at(70)).unwrap(), Ok(2), "a clan the database lacks can still be founded");
}

#[test]
fn members_join_by_invite_and_rank_rules_hold() {
    let mut b = two_member_clan();
    assert_eq!(b.clan(1).unwrap().members.iter().map(|m| m.steam_id).collect::<Vec<_>>(), [A, B]);
    assert_eq!(b.invite(1, C, B, at(4)).unwrap(), NoPermission, "Member cannot invite");
    assert_eq!(b.kick(1, A, B, at(4)).unwrap(), NoPermission);
    assert_eq!(b.kick(1, A, A, at(4)).unwrap(), CannotKickLeader, "the only leader cannot leave");
    assert_eq!(b.set_player_role(1, A, 2, A, at(4)).unwrap(), CannotDemoteLeader);
    assert_eq!(b.set_player_role(1, B, 1, A, at(5)).unwrap(), Success, "promoted to leader");
    assert_eq!(b.kick(1, A, A, at(6)).unwrap(), Success, "another leader remains");
    assert_eq!(b.kick(1, B, B, at(7)).unwrap(), Success, "the last member out disbands");
    assert!(b.clan(1).is_none());
    assert_eq!(b.get(1, at(8)).unwrap(), Err(NotFound));
}

#[test]
fn roles_are_created_swapped_and_deleted_by_the_leader() {
    let mut b = two_member_clan();
    let officer = Role { name: "Officer".into(), ..Default::default() };
    assert_eq!(b.create_role(1, &officer, B, at(4)).unwrap(), NoPermission);
    assert_eq!(b.create_role(1, &officer, A, at(4)).unwrap(), Success);
    assert_eq!(b.create_role(1, &officer, A, at(5)).unwrap(), DuplicateName);
    assert_eq!(b.swap_role_ranks(1, 1, 3, A, at(6)).unwrap(), CannotSwapLeader);
    assert_eq!(b.swap_role_ranks(1, 2, 3, A, at(6)).unwrap(), Success);
    let ranks: Vec<(i32, i32)> = b.clan(1).unwrap().roles.iter().map(|r| (r.role_id, r.rank)).collect();
    assert_eq!(ranks, [(1, 1), (3, 2), (2, 3)]);
    assert_eq!(b.delete_role(1, 2, A, at(7)).unwrap(), RoleNotEmpty, "B holds Member");
    assert_eq!(b.delete_role(1, 1, A, at(7)).unwrap(), CannotDeleteLeader);
    assert_eq!(b.delete_role(1, 3, A, at(7)).unwrap(), Success);
    let logs = b.logs(1, 100, A).unwrap().unwrap();
    let events: Vec<&str> = logs.iter().map(|l| l.event.as_str()).collect();
    assert_eq!(events, ["delete_role", "swap_roles", "create_role", "accept_invite", "invite", "founded"]);
    assert_eq!(b.logs(1, 100, B).unwrap(), Err(NoPermission));
}

const MANAGER_ID: u64 = 900_001;
const RESULT: u32 = 1;
const CREATE_CLAN: u32 = 4_017_901_233;
const SWAP_ROLES: u32 = 738_181_899;

fn with_manager() -> Harness {
    let mut h = Harness::new();
    let w = h.sim.world_mut();
    w.resource_mut::<StringPool>().insert("Client_ReceiveActionResult", RESULT);
    let net = Networkable {
        id: crate::entity::NetId(MANAGER_ID),
        prefab_id: 1_817_273_498,
        group: Some(crate::entity::visibility::GLOBAL_GROUP),
        creation_frame: 0,
    };
    let e = w.spawn((net, Transform::default())).id();
    w.resource_mut::<NetIndex>().0.insert(crate::entity::NetId(MANAGER_ID), e);
    h.join(1, A);
    h
}

fn call(h: &mut Harness, name_id: u32, args: Vec<u8>) -> Vec<NetCommand> {
    h.send(1, RpcMessage { entity: MANAGER_ID, name_id, args }.encode().unwrap())
}

fn results(out: &[NetCommand]) -> Vec<ClanActionResult> {
    packets(out, 1)
        .into_iter()
        .filter_map(|p| match p {
            Packet::RpcMessage(r) if r.name_id == RESULT => Some(NetReader::new(&r.args).proto(Limits::rpc()).unwrap()),
            _ => None,
        })
        .collect()
}

fn create_args(req: i32, name: &str) -> Vec<u8> {
    crate::deployable::ctx::Args::new().i32(req).string(name).0
}

#[test]
fn rpcs_answer_with_action_results() {
    let mut h = with_manager();
    let r = results(&call(&mut h, CREATE_CLAN, create_args(7, "Wolves")));
    assert_eq!(r.len(), 1);
    assert_eq!((r[0].request_id, r[0].result, r[0].has_clan_info), (7, Success as i32, true));
    assert_eq!(r[0].clan_info.as_ref().unwrap().name.as_deref(), Some("Wolves"));

    let swap = || crate::deployable::ctx::Args::new().i32(3).i32(2).i32(3).0;
    let r = results(&call(&mut h, SWAP_ROLES, swap()));
    assert_eq!((r[0].request_id, r[0].result, r[0].has_clan_info), (3, CantModifyClanHere as i32, false));

    let out = call(&mut h, SWAP_ROLES, vec![1, 0]);
    assert!(results(&out).is_empty() && kicked(&out, 1).is_none(), "a short read is logged, not kicked");
    assert_eq!(results(&call(&mut h, SWAP_ROLES, swap())).len(), 1, "the third call this second");
    assert!(results(&call(&mut h, SWAP_ROLES, swap())).is_empty(), "CallsPerSecond(3)");
}

#[test]
fn edits_need_no_clan_table_once_the_convar_is_off() {
    let mut h = with_manager();
    call(&mut h, CREATE_CLAN, create_args(1, "Wolves"));
    assert!(crate::clans::set_convar(h.sim.world_mut(), "clan.editsrequireclantable", "false"));
    let swap = crate::deployable::ctx::Args::new().i32(3).i32(2).i32(3).0;
    let r = results(&call(&mut h, SWAP_ROLES, swap));
    assert_eq!((r[0].request_id, r[0].result), (3, NotFound as i32), "past the table check: there is no role 3");
}

fn clan_chat(out: &[NetCommand]) -> Vec<String> {
    packets(out, 1)
        .into_iter()
        .filter_map(|p| match p {
            Packet::ConsoleCommandS2C(l) if l.0.starts_with("chat.add2 \"5\"") => Some(l.0),
            _ => None,
        })
        .collect()
}

fn say(h: &mut Harness, text: &str) -> Vec<NetCommand> {
    let mut out = h.send(1, rsf_net::ConsoleCommandC2S(format!("chat.clansay {text}")).encode().unwrap());
    for _ in 0..30 {
        out.extend(h.advance(std::time::Duration::from_millis(50)));
    }
    out
}

#[test]
fn clan_chat_goes_out_with_the_next_events_to_members() {
    let mut h = with_manager();
    assert!(clan_chat(&say(&mut h, "hi")).is_empty(), "no clan yet");
    call(&mut h, CREATE_CLAN, create_args(1, "Wolves"));
    for _ in 0..30 {
        h.advance(std::time::Duration::from_millis(50));
    }
    let out = say(&mut h, "\"  hi   there \"");
    assert_eq!(clan_chat(&out), [format!("chat.add2 \"5\" \"{A}\" \"hi there\" \"player{A}\" \"#5af\" \"1\"")]);
}

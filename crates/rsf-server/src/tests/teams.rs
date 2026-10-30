//! Teams (`team`: create, info snapshots and their invoke, leave) and the local clan backend's
//! result codes (`clan::backend`).

use std::time::Duration;

use rsf_net::Packet;
use rsf_proto::generated::protobuf::PlayerTeam;
use rsf_proto::{Limits, Message};

use super::admin_give::admin;
use super::harness::{A_ID, packets};
use crate::clan::{ClanResult, Clans};

const TEAM_INFO: u32 = 1_029_908_264;
const CLEAR_TEAM: u32 = 3_534_739_241;

fn rpcs(out: &[crate::net::NetCommand], id: u32) -> Vec<Vec<u8>> {
    packets(out, 1)
        .into_iter()
        .filter_map(|p| match p {
            Packet::RpcMessage(r) if r.entity == A_ID && r.name_id == id => Some(r.args),
            _ => None,
        })
        .collect()
}

#[test]
fn a_created_team_sends_its_info_then_every_few_seconds() {
    let mut c = admin();
    let out = c.console("relationshipmanager.trycreateteam");
    let infos = rpcs(&out, TEAM_INFO);
    assert_eq!(infos.len(), 1, "AddPlayer's MarkDirty");
    let t = PlayerTeam::decode(&infos[0], Limits::NONE).unwrap();
    assert_eq!((t.team_id, t.team_leader, t.members.len()), (1, 7, 1));
    assert!(t.members[0].online);
    let n: usize = (0..100).map(|_| rpcs(&c.h.advance(Duration::from_millis(100)), TEAM_INFO).len()).sum();
    assert!((2..=4).contains(&n), "TeamUpdate every 4 ± 1 s: {n} in 10 s");
    let out = c.console("relationshipmanager.leaveteam");
    assert_eq!(rpcs(&out, CLEAR_TEAM).len(), 2, "RemovePlayer's ClearTeam, then leaveteam's");
    assert!(rpcs(&c.h.advance(Duration::from_secs(6)), TEAM_INFO).is_empty());
}

#[test]
fn the_local_clan_backend_answers_with_vanilla_results() {
    let mut c = Clans { max_members: 2, ..Default::default() };
    let id = c.create(1, "rsf bot", 10).unwrap();
    assert_eq!(c.create(2, "RSF BOT", 11), Err(ClanResult::DuplicateName));
    assert_eq!(c.create(1, "other", 11), Err(ClanResult::AlreadyInAClan));
    assert_eq!(c.invite(id, 2, 9, 12), ClanResult::NoPermission, "not a member");
    assert_eq!(c.invite(id, 2, 1, 12), ClanResult::Success);
    assert_eq!(c.invite(id, 2, 1, 12), ClanResult::Fail, "already invited");
    assert_eq!(c.accept_invite(id, 2, 13), ClanResult::Success);
    assert_eq!(c.invite(id, 3, 1, 14), ClanResult::ClanIsFull);
    assert_eq!(c.kick(id, 1, 1, 15), ClanResult::CannotKickLeader, "the only leader");
    assert_eq!(c.kick(id, 1, 2, 15), ClanResult::NoPermission, "a member kicking the leader");
    assert_eq!(c.delete_role(id, 2, 1, 16), ClanResult::RoleNotEmpty);
    assert_eq!(c.swap_role_ranks(id, 1, 2, 1, 16), ClanResult::CannotSwapLeader);
    assert_eq!(c.kick(id, 2, 2, 17), ClanResult::Success, "leaving");
    assert_eq!(c.kick(id, 1, 1, 18), ClanResult::Success, "the last member disbands");
    assert!(c.get(id).is_err() && c.clan_of(1).is_none());
}

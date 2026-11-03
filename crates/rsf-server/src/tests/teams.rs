//! Teams (`teams`) through the client console.

use rsf_net::{ConsoleCommandC2S, NetReader, Packet, Payload};
use rsf_proto::Limits;
use rsf_proto::generated::protobuf::PlayerTeam;

use super::harness::*;
use crate::net::NetCommand;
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

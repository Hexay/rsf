//! Team and clan pins (rsf_server::team::pins, rsf_server::clan::pins): when vanilla sent each
//! member's `CLIENT_ReceiveTeamInfo` (its `TeamUpdate` invoke is jittered by `Random.Range`), and
//! the clans its stream showed that existed when the window opened (vanilla keeps them in
//! `clans.289.db`, outside the window's save).

use std::collections::BTreeMap;

use capdiff::names::Names;
use rsf_net::{Direction, NetReader, Packet};
use rsf_proto::Limits;
use rsf_proto::generated::protobuf::{ClanActionResult, ClanInfo, ClanLeaderboard};
use serde_json::{Value, json};

use crate::group::{Group, Member};

/// Pins'-clock seconds of each `CLIENT_ReceiveTeamInfo` to `m`'s own player in its cut.
pub fn team_updates(g: &Group, m: &Member, names: &Names) -> Vec<f64> {
    let own = m.plan.session.own_id;
    m.plan
        .session
        .packets
        .iter()
        .filter(|p| p.dir == Direction::ServerToClient && p.t < m.life.end)
        .filter(|p| matches!(&p.packet, Some(Packet::RpcMessage(r)) if Some(r.entity) == own && names.get(r.name_id) == "client_receiveteaminfo"))
        .map(|p| m.unix(p.t) - g.origin())
        .collect()
}

fn clan_json(c: &ClanInfo) -> Value {
    let roles: Vec<Value> = c
        .roles
        .iter()
        .map(|r| {
            json!({"id": r.role_id, "rank": r.rank, "name": r.name, "can_set_motd": r.can_set_motd,
                "can_set_logo": r.can_set_logo, "can_invite": r.can_invite, "can_kick": r.can_kick,
                "can_promote": r.can_promote, "can_demote": r.can_demote,
                "can_set_player_notes": r.can_set_player_notes, "can_access_logs": r.can_access_logs,
                "can_access_score_events": r.can_access_score_events})
        })
        .collect();
    let members: Vec<Value> = c
        .members
        .iter()
        .map(|m| json!({"steam_id": m.steam_id, "role_id": m.role_id, "joined": m.joined, "last_seen": m.last_seen, "notes": m.notes}))
        .collect();
    let invites: Vec<Value> = c
        .invites
        .iter()
        .map(|i| json!({"steam_id": i.steam_id, "recruiter": i.recruiter, "timestamp": i.timestamp}))
        .collect();
    json!({"id": c.clan_id, "name": c.name, "created": c.created, "creator": c.creator, "motd": c.motd,
        "motd_timestamp": c.motd_timestamp, "motd_author": c.motd_author, "color": c.color, "score": c.score,
        "roles": roles, "members": members, "invites": invites})
}

/// `clans`: each clan's first `ClanInfo` (an action result's) or leaderboard entry in the
/// capture, minus the clans founded inside the window (`created` after its start).
pub fn clans(g: &Group, names: &Names) -> Vec<Value> {
    let start_ms = (g.origin() * 1000.0) as i64;
    let mut seen: BTreeMap<i64, Value> = BTreeMap::new();
    let mut founded = Vec::new();
    for p in g.merged.session.packets.iter().filter(|p| p.dir == Direction::ServerToClient) {
        let Some(Packet::RpcMessage(r)) = &p.packet else { continue };
        match names.get(r.name_id).as_str() {
            "client_receiveactionresult" => {
                let Ok(res) = NetReader::new(&r.args).proto::<ClanActionResult>(Limits::rpc()) else { continue };
                let Some(c) = res.clan_info.as_deref() else { continue };
                if c.created >= start_ms {
                    founded.push(c.clan_id);
                }
                seen.entry(c.clan_id).or_insert_with(|| clan_json(c));
            }
            "client_receiveclanleaderboard" => {
                let Ok(lb) = NetReader::new(&r.args).proto::<ClanLeaderboard>(Limits::rpc()) else { continue };
                for e in &lb.entries {
                    seen.entry(e.clan_id).or_insert_with(|| json!({"id": e.clan_id, "name": e.name, "score": e.score}));
                }
            }
            _ => {}
        }
    }
    seen.into_iter().filter(|(id, _)| !founded.contains(id)).map(|(_, v)| v).collect()
}

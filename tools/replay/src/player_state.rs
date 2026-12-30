//! The server's `rsf.pins` `player_view_angles`, `player_missions` and `accepted_missions`
//! (rsf_server::entity::player_pins): players' state from before the window, read off vanilla's first
//! snapshots of them, and the points drawn for the missions accepted in it.

use std::collections::{BTreeMap, HashSet};

use base64::Engine;
use capdiff::names::Names;
use rsf_net::{Direction, NetReader, Packet};
use rsf_proto::Limits;
use rsf_proto::generated::protobuf::{ClanActionResult, MapNoteList, Missions, PlayerTeam};

use crate::plan::Plan;

/// (uid → its first snapshot's `baseEntity.rot`, userid → base64 `missions` of its first owner
/// snapshot). Owner snapshots are the ones carrying `metabolism`; one with `missions` before the
/// owner's EnterGame means PlayerState held them already. `plan` holds every connection's lines.
pub fn player_state(plan: &Plan) -> (BTreeMap<u64, [f32; 3]>, BTreeMap<u64, String>) {
    let (mut seen, mut owners) = (HashSet::new(), HashSet::new());
    let (mut view, mut missions) = (BTreeMap::new(), BTreeMap::new());
    for p in plan.session.packets.iter().filter(|p| p.dir == Direction::ServerToClient) {
        let Some(Packet::Entities(msg)) = p.packet() else { continue };
        let (Some(n), Some(bp)) = (&msg.entity.base_networkable, &msg.entity.base_player) else { continue };
        if seen.insert(n.uid.0)
            && let Some(r) = msg.entity.base_entity.as_ref().map(|b| &b.rot)
            && (r.x, r.y, r.z) != (0.0, 0.0, 0.0)
        {
            view.insert(n.uid.0, [r.x, r.y, r.z]);
        }
        if bp.metabolism.is_some() && owners.insert(bp.userid)
            && let Some(m) = &bp.missions
            && let Ok(bytes) = rsf_proto::Message::to_bytes(m.as_ref())
        {
            missions.insert(bp.userid, base64::engine::general_purpose::STANDARD.encode(bytes));
        }
    }
    (view, missions)
}

/// Clan id → member → `lastSeen` in vanilla's first `ClanInfo` of the clan. `UpdateLastSeen` writes only the
/// database; the clan in memory keeps the time of its last refresh, which `window.clans.db` lacks.
pub fn clan_last_seen(plan: &Plan, names: &Names) -> BTreeMap<i64, BTreeMap<u64, i64>> {
    let mut out: BTreeMap<i64, BTreeMap<u64, i64>> = BTreeMap::new();
    for p in plan.session.packets.iter().filter(|p| p.dir == Direction::ServerToClient) {
        let Some(Packet::RpcMessage(r)) = p.packet() else { continue };
        if names.get(r.name_id) != "client_receiveactionresult" {
            continue;
        }
        let Ok(result) = NetReader::new(&r.args).proto::<ClanActionResult>(Limits::rpc()) else { continue };
        if let Some(c) = result.clan_info {
            out.entry(c.clan_id).or_insert_with(|| c.members.iter().map(|m| (m.steam_id, m.last_seen)).collect());
        }
    }
    out
}

/// The RPCs that change a player's `State.pointsOfInterest`.
const MARKER_RPCS: [&str; 5] =
    ["server_addmarker", "server_updatemarker", "server_removepointofinterest", "server_clearmapmarkers", "server_clearpointsofinterest"];

/// Team leader → base64 MapNoteList of its `leaderMapNotes` as the window began at `start`: the last team info
/// before it, else the first one before the leader's own marker RPCs of the window.
pub fn points_of_interest(plan: &Plan, start: f64, names: &Names) -> BTreeMap<u64, String> {
    let mut users: BTreeMap<u64, u64> = BTreeMap::new();
    for p in plan.session.packets.iter().filter(|p| p.dir == Direction::ServerToClient) {
        let Some(Packet::Entities(msg)) = p.packet() else { continue };
        if let (Some(n), Some(bp)) = (&msg.entity.base_networkable, &msg.entity.base_player) {
            users.insert(n.uid.0, bp.userid);
        }
    }
    let (mut notes, mut changed) = (BTreeMap::new(), HashSet::new());
    for p in &plan.session.packets {
        let Some(Packet::RpcMessage(r)) = p.packet() else { continue };
        let name = names.get(r.name_id);
        if p.dir == Direction::ClientToServer && MARKER_RPCS.contains(&name.to_lowercase().as_str()) {
            let Some(&user) = users.get(&r.entity) else { continue };
            if p.t < start {
                notes.remove(&user);
            } else {
                changed.insert(user);
            }
        } else if p.dir == Direction::ServerToClient && name == "client_receiveteaminfo" {
            let Ok(team) = NetReader::new(&r.args).proto::<PlayerTeam>(Limits::rpc()) else { continue };
            if p.t < start {
                notes.insert(team.team_leader, team.leader_map_notes);
            } else if !changed.contains(&team.team_leader) {
                notes.entry(team.team_leader).or_insert(team.leader_map_notes);
            }
        }
    }
    let encoded = |notes| rsf_proto::Message::to_bytes(&MapNoteList { notes }).ok().map(|b| base64::engine::general_purpose::STANDARD.encode(b));
    notes.into_iter().filter(|(_, n)| !n.is_empty()).filter_map(|(user, n)| Some((user, encoded(n)?))).collect()
}

/// userid → base64 `Missions` of the mission instances its owner snapshots first showed after the
/// first one: each acceptance of the window, in order, with the points vanilla drew for it.
pub fn accepted_missions(plan: &Plan) -> BTreeMap<u64, String> {
    let mut known: BTreeMap<u64, HashSet<(u32, i64)>> = BTreeMap::new();
    let mut accepted: BTreeMap<u64, Missions> = BTreeMap::new();
    for p in plan.session.packets.iter().filter(|p| p.dir == Direction::ServerToClient) {
        let Some(Packet::Entities(msg)) = p.packet() else { continue };
        let Some(bp) = msg.entity.base_player.as_ref().filter(|b| b.metabolism.is_some()) else { continue };
        let first = !known.contains_key(&bp.userid);
        let seen = known.entry(bp.userid).or_default();
        for m in bp.missions.iter().flat_map(|m| &m.missions) {
            let start = m.instance_data.as_ref().map_or(0, |d| d.start_time_utc_seconds);
            if seen.insert((m.mission_id, start)) && !first {
                accepted.entry(bp.userid).or_default().missions.push(m.clone());
            }
        }
    }
    let encoded = |m: Missions| rsf_proto::Message::to_bytes(&m).ok().map(|b| base64::engine::general_purpose::STANDARD.encode(b));
    accepted.into_iter().filter_map(|(user, m)| Some((user, encoded(m)?))).collect()
}

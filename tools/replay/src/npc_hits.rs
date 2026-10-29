//! rsf.pins `npc_hits` (rsf_server::combat::npc_hits): the hits vanilla's NPCs (scarecrows,
//! scientists — AI the server does not run) landed on the replayed players, read off each
//! player's `DirectionalDamage` whose `PointStart` lies at an NPC.

use std::collections::HashMap;

use capdiff::names::Names;
use rsf_net::{Direction, NetReader, Packet};
use serde::Serialize;

use crate::group::{Group, Member};

const NPCS: &str = "assets/prefabs/npc/";
const PLAYER: &str = "assets/prefabs/player/player.prefab";
/// `PointStart` is the attacker's position (an NPC's root; a player's eyes).
const ATTACKER_RANGE: f32 = 3.0;
const EYE_HEIGHT: f32 = 1.5;

#[derive(Debug, Clone, Serialize)]
pub struct NpcHit {
    /// Pins'-clock seconds.
    pub t: f64,
    pub userid: u64,
    pub npc: u64,
    pub point_start: [f32; 3],
    pub damage_type: usize,
    /// `DirectionalDamage`'s amount: after the player's protection, rounded up.
    pub damage: f32,
    /// A player-type NPC's `displayName (userID)` (its snapshot's `basePlayer`), as the death
    /// line names it.
    pub killer: Option<String>,
}

/// An NPC or player seen in the stream.
struct Seen {
    npc: bool,
    pos: [f32; 3],
    killer: Option<String>,
}

fn dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

pub fn npc_hits(g: &Group, names: &Names) -> Vec<NpcHit> {
    let mut out: Vec<NpcHit> = g.members.iter().flat_map(|m| member_hits(g, m, names)).collect();
    out.sort_by(|a, b| a.t.total_cmp(&b.t));
    out.dedup_by(|a, b| a.userid == b.userid && (a.t - b.t).abs() < 1e-6);
    out
}

fn member_hits(g: &Group, m: &Member, names: &Names) -> Vec<NpcHit> {
    let s = &m.plan.session;
    // Last position seen: a player's at eye height.
    let mut seen: HashMap<u64, Seen> = HashMap::new();
    let mut out = Vec::new();
    for p in s.packets.iter().filter(|p| p.dir == Direction::ServerToClient && p.t <= m.life.end) {
        match &p.packet {
            Some(Packet::Entities(e)) => {
                let (Some(n), Some(b)) = (&e.entity.base_networkable, e.entity.base_entity.as_deref()) else { continue };
                let path = names.get(n.prefab_id);
                let npc = path.starts_with(NPCS) && !path.contains("corpse");
                if !npc && path != PLAYER {
                    continue;
                }
                let lift = if npc { 0.0 } else { EYE_HEIGHT };
                let killer = e.entity.base_player.as_deref().map(|bp| {
                    format!("{} ({})", bp.name.as_deref().unwrap_or_default(), bp.userid)
                });
                let pos = [b.pos.x, b.pos.y + lift, b.pos.z];
                seen.insert(n.uid.0, Seen { npc, pos, killer });
            }
            Some(Packet::EntityPosition(e)) => {
                if let Some(v) = seen.get_mut(&e.id) {
                    let lift = if v.npc { 0.0 } else { EYE_HEIGHT };
                    v.pos = [e.position.x, e.position.y + lift, e.position.z];
                }
            }
            Some(Packet::RpcMessage(r))
                if names.get(r.name_id) == "directionaldamage" && Some(r.entity) == s.own_id && p.t > m.life.finish_loading =>
            {
                let mut rd = NetReader::new(&r.args);
                let (Ok(x), Ok(y), Ok(z), Ok(kind), Ok(amount)) = (rd.f32(), rd.f32(), rd.f32(), rd.i32(), rd.i32()) else { continue };
                let at = [x, y, z];
                let nearest = seen
                    .iter()
                    .filter(|&(&u, v)| Some(u) != s.own_id && dist(v.pos, at) <= ATTACKER_RANGE)
                    .min_by(|a, b| dist(a.1.pos, at).total_cmp(&dist(b.1.pos, at)));
                if let Some((&npc, v)) = nearest.filter(|(_, v)| v.npc) {
                    let t = m.unix(p.t) - g.origin();
                    let killer = v.killer.clone();
                    out.push(NpcHit { t, userid: s.userid, npc, point_start: at, damage_type: kind as usize, damage: amount as f32, killer });
                }
            }
            _ => {}
        }
    }
    out
}

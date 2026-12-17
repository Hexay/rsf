//! rsf.pins `npc_hits` (rsf_server::combat::npc_hits): the hits vanilla's NPCs (scarecrows,
//! scientists, player turrets — AI the server does not run) landed on the replayed
//! players, read off each player's `DirectionalDamage` whose `PointStart` lies at an NPC. The
//! monuments' sentries are not pinned: the server runs their targeting (`clocks::sentry`).
//! An immortal (god) player's `Hurt` returns before `DirectionalDamage`: a melee strike on one
//! shows only as `TakeDamageHit`, `aiStrikeDelay` after the NPC's `Signal.Attack` swing
//! (`BaseMelee.ServerUse` → `ServerUse_Strike`), and is pinned from that pair.

use std::collections::HashMap;

use capdiff::names::Names;
use rsf_net::{Direction, NetReader, Packet};
use serde::Serialize;

use crate::animals::{BITE, Bite};
use crate::group::{Group, Member};

const PLAYER: &str = "assets/prefabs/player/player.prefab";
/// `PointStart` is the attacker's position (an NPC's root; a player's eyes).
const ATTACKER_RANGE: f32 = 3.0;
const EYE_HEIGHT: f32 = 1.5;
/// Both pins read one `DirectionalDamage` onto the pins' clock (float shifts apart).
const SAME_HIT: f64 = 0.01;
/// `DamageType.Explosion`.
const EXPLOSION: usize = 16;
/// A blast's `DirectionalDamage`s go out in its frame, around the grenade's `Kill` (pins' clock).
const GRENADE_HIT: f64 = 0.1;
/// `DirectionalDamage` and `TakeDamageHit` of one hit go out in the same frame.
const SAME_FRAME: f64 = 0.05;
/// `ServerUse_Strike` runs `aiStrikeDelay` (0.1 or 0.2 s, out/truth entities.json) after the swing, plus a frame.
const STRIKE_WINDOW: f64 = 0.3;
const SIGNAL_ATTACK: i32 = 0;
/// `DamageType.Slash`: `ServerUse_Strike`'s.
const SLASH: usize = 10;
/// An immortal victim's `Hurt` returns before reading the amount (no `DirectionalDamage` shows it):
/// any positive one lands alike.
const IMMORTAL_STRIKE: f32 = 1.0;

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

/// Every NPC's death-line name (`displayName (userID)`) any member's stream showed, by net id.
pub fn killers(g: &Group, names: &Names) -> HashMap<u64, String> {
    let mut out = HashMap::new();
    for m in &g.members {
        for p in m.plan.session.packets.iter().filter(|p| p.dir == Direction::ServerToClient) {
            let Some(Packet::Entities(e)) = p.packet()else { continue };
            let (Some(n), Some(bp)) = (&e.entity.base_networkable, e.entity.base_player.as_deref()) else { continue };
            if is_npc(&names.get(n.prefab_id)) {
                out.insert(n.uid.0, killer(bp));
            }
        }
    }
    out
}

fn is_npc(path: &str) -> bool {
    // Scientists live under `assets/rust.ai/agents/npcplayer/` (hunt-12 s14).
    crate::npcs::ROOTS.iter().any(|r| path.starts_with(r)) && !path.contains("corpse")
}

fn killer(bp: &rsf_proto::generated::protobuf::BasePlayer) -> String {
    format!("{} ({})", bp.name.as_deref().unwrap_or_default(), bp.userid)
}

/// The same `DirectionalDamage` within range of an NPC and an animal lands once: a Bite is the
/// animal's (`State_AnimalBite`'s default type), anything else the NPC's (`ServerUse_Strike`'s Slash).
pub fn split_with_bites(hits: &mut Vec<NpcHit>, bites: &mut Vec<Bite>) {
    let same = |h: &NpcHit, b: &Bite| h.userid == b.userid && (h.t - b.t).abs() < SAME_HIT;
    hits.retain(|h| h.damage_type != BITE || !bites.iter().any(|b| same(h, b)));
    bites.retain(|b| b.userid == 0 || !hits.iter().any(|h| same(h, b)));
}

/// An NPC's pinned grenade (`npc_throws`) goes off in ours and lands its own blast: the
/// Explosion hits it made on the wire are not pinned again (they landed twice).
pub fn drop_thrown(hits: &mut Vec<NpcHit>, throws: &[crate::npc_throws::Throw]) {
    let blast = |h: &NpcHit| throws.iter().any(|t| t.thrower == h.npc && t.boom.is_some_and(|b| (h.t - b).abs() <= GRENADE_HIT));
    hits.retain(|h| h.damage_type != EXPLOSION || !blast(h));
}

fn member_hits(g: &Group, m: &Member, names: &Names) -> Vec<NpcHit> {
    let s = &m.plan.session;
    // Last position seen: a player's at eye height.
    let mut seen: HashMap<u64, Seen> = HashMap::new();
    let mut out = Vec::new();
    let mut swings: HashMap<u64, f64> = HashMap::new();
    let mut last_directional = f64::NEG_INFINITY;
    for p in s.packets.iter().filter(|p| p.dir == Direction::ServerToClient && p.t <= m.life.end) {
        match p.packet(){
            Some(Packet::Entities(e)) => {
                let (Some(n), Some(b)) = (&e.entity.base_networkable, e.entity.base_entity.as_deref()) else { continue };
                let path = names.get(n.prefab_id);
                let npc = is_npc(&path);
                if !npc && path != PLAYER {
                    continue;
                }
                let lift = if npc { 0.0 } else { EYE_HEIGHT };
                let killer = e.entity.base_player.as_deref().map(killer);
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
                if names.get(r.name_id) == "signalfromserverex"
                    && seen.get(&r.entity).is_some_and(|v| v.npc)
                    && NetReader::new(&r.args).i32().ok() == Some(SIGNAL_ATTACK) =>
            {
                swings.insert(r.entity, p.t);
            }
            Some(Packet::RpcMessage(r))
                if names.get(r.name_id) == "takedamagehit"
                    && Some(r.entity) == s.own_id
                    && p.t > m.life.finish_loading
                    && p.t - last_directional > SAME_FRAME =>
            {
                let Some(own) = s.own_id.and_then(|o| seen.get(&o)).map(|v| [v.pos[0], v.pos[1] - EYE_HEIGHT, v.pos[2]]) else { continue };
                let striker = swings
                    .iter()
                    .filter(|&(u, &t)| p.t - t <= STRIKE_WINDOW && seen.get(u).is_some_and(|v| dist(v.pos, own) <= ATTACKER_RANGE))
                    .max_by(|a, b| a.1.total_cmp(b.1).then(b.0.cmp(a.0)))
                    .map(|(&u, _)| u);
                let Some(npc) = striker else { continue };
                swings.remove(&npc);
                let v = &seen[&npc];
                let t = m.unix(p.t) - g.origin();
                out.push(NpcHit { t, userid: s.userid, npc, point_start: v.pos, damage_type: SLASH, damage: IMMORTAL_STRIKE, killer: v.killer.clone() });
            }
            Some(Packet::RpcMessage(r))
                if names.get(r.name_id) == "directionaldamage" && Some(r.entity) == s.own_id && p.t > m.life.finish_loading =>
            {
                last_directional = p.t;
                let mut rd = NetReader::new(&r.args);
                let (Ok(x), Ok(y), Ok(z), Ok(kind), Ok(amount)) = (rd.f32(), rd.f32(), rd.f32(), rd.i32(), rd.i32()) else { continue };
                let at = [x, y, z];
                let nearest = seen
                    .iter()
                    .filter(|&(&u, v)| Some(u) != s.own_id && dist(v.pos, at) <= ATTACKER_RANGE)
                    .min_by(|a, b| dist(a.1.pos, at).total_cmp(&dist(b.1.pos, at)).then(a.0.cmp(b.0)));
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

#[cfg(test)]
mod tests {
    use super::*;

    const SLASH: usize = 10;

    fn hit(t: f64, userid: u64, damage_type: usize) -> NpcHit {
        NpcHit { t, userid, npc: 2650, point_start: [0.0; 3], damage_type, damage: 16.0, killer: None }
    }

    fn bite(t: f64, userid: u64, damage_type: usize) -> Bite {
        Bite { t, attacker: 2695, target: 0, userid, damage: 35.0, damage_type, pos: None, victim: 0 }
    }

    /// batch-2 s2: a bear and the scarecrow both within 3 m of the same DirectionalDamage — the
    /// bite went to both pins and landed twice. One hit each, by type; the rest untouched.
    #[test]
    fn one_directional_damage_lands_once_by_its_type() {
        let mut hits = vec![hit(5.01, 1, BITE), hit(13.079, 4, SLASH), hit(67.08, 4, SLASH)];
        let mut bites = vec![bite(5.010_001, 1, BITE), bite(67.080_002, 4, SLASH), bite(70.0, 7, BITE)];
        split_with_bites(&mut hits, &mut bites);
        let h: Vec<f64> = hits.iter().map(|h| h.t).collect();
        let b: Vec<f64> = bites.iter().map(|b| b.t).collect();
        assert_eq!(h, [13.079, 67.08], "the bite is the bear's");
        assert_eq!(b, [5.010_001, 70.0], "the slash is the scarecrow's");
    }
}

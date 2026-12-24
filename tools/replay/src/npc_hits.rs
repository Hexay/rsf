//! rsf.pins `npc_hits` (rsf_server::combat::npc_hits): the hits vanilla's NPCs (scarecrows,
//! scientists — AI the server does not run) landed on the replayed players: each player's
//! `DirectionalDamage` whose recorded initiator ([`initiators`]) is one. Any other hit (sentry, SAM site,
//! fire, `kill`) is the server's own to simulate.
//! An immortal (god) player's `Hurt` returns before `DirectionalDamage`: a melee strike on one
//! shows only as `TakeDamageHit`, `aiStrikeDelay` after the NPC's `Signal.Attack` swing
//! (`BaseMelee.ServerUse` → `ServerUse_Strike`), and is pinned from that pair.

use std::collections::HashMap;
use std::sync::Arc;

use capdiff::names::Names;
use capdiff::session::Pkt;
use rsf_net::{Direction, NetReader, Packet};
use serde::Serialize;

use crate::animals::{BITE, Bite};
use crate::hit_health::Health;
use crate::group::{Group, Member};

/// An immortal victim's striker stood this near at its swing.
const STRIKER_RANGE: f32 = 3.0;
/// Both pins read one `DirectionalDamage` onto the pins' clock (float shifts apart).
const SAME_HIT: f64 = 0.01;
/// `DamageType.Explosion`.
const EXPLOSION: usize = 16;
/// A blast's `DirectionalDamage`s go out in its frame, around the grenade's `Kill` (pins' clock).
const GRENADE_HIT: f64 = 0.1;
/// `DirectionalDamage` and `TakeDamageHit` of one hit go out in the same frame.
pub const SAME_FRAME: f64 = 0.05;
/// `ServerUse_Strike` runs `aiStrikeDelay` (0.1 or 0.2 s, out/truth entities.json) after the swing, plus a frame.
const STRIKE_WINDOW: f64 = 0.3;
const SIGNAL_ATTACK: i32 = 0;
/// `ImpactEffect`'s particle for a hit on Flesh.
pub const FLESH_FX: &str = "fleshbloodimpact";
/// `DamageType.Bullet`: `BaseProjectile.ServerUse`'s.
pub const BULLET: usize = 9;
/// `DamageType.Slash`: `ServerUse_Strike`'s.
pub const SLASH: usize = 10;
/// An immortal victim's `Hurt` returns before reading the amount (no `DirectionalDamage` shows it):
/// any positive one lands alike.
pub const IMMORTAL_STRIKE: f32 = 1.0;

#[derive(Debug, Clone, Serialize)]
pub struct NpcHit {
    /// Pins'-clock seconds.
    pub t: f64,
    pub userid: u64,
    pub npc: u64,
    pub point_start: [f32; 3],
    pub damage_type: usize,
    /// After the player's protection ([`Health::damage`]).
    pub damage: f32,
    /// A gun hit's `HitPositionLocal`: the Flesh `ImpactEffect` `BaseProjectile.ServerUse` runs right after its
    /// `OnAttacked`. None for a hit only the probes show (`probe_npc_hits`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub impact: Option<[f32; 3]>,
    /// A player-type NPC's `displayName (userID)` (its snapshot's `basePlayer`), as the death
    /// line names it.
    pub killer: Option<String>,
}

fn dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

pub fn npc_hits(g: &Group, names: &Names) -> Vec<NpcHit> {
    let killers = killers(g, names);
    let by = initiators(&g.merged.session.packets, names);
    let mut out: Vec<NpcHit> = g.members.iter().flat_map(|m| member_hits(g, m, names, &killers, &by)).collect();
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

/// Each `DirectionalDamage`'s initiator, for hits by a `BasePlayer` (NPCs included). One `Hurt` sends, in
/// order, the attacker's `SetHostileLength` (`MarkHostileFor`), the victim's `Client_SetJustAttacked`, then
/// the victim's `DirectionalDamage`; an NPC's own RPC has no recipient, so `packets` is the whole capture.
/// A fireball, trap, turret, animal or `kill` sends no `SetHostileLength`.
/// TODO(exact): nor does an NPC in a safe zone (`MarkHostileFor` returns): its hits go unpinned.
fn initiators(packets: &[Pkt], names: &Names) -> HashMap<*const Packet, u64> {
    let mut out = HashMap::new();
    let mut frame: Option<&Pkt> = None;
    let mut marked: Option<u64> = None;
    let mut attacked: HashMap<u64, u64> = HashMap::new();
    for p in packets.iter().filter(|p| p.dir == Direction::ServerToClient) {
        let Some(Packet::RpcMessage(r)) = p.packet() else { continue };
        let name = names.get(r.name_id);
        if !["sethostilelength", "client_setjustattacked", "directionaldamage"].contains(&name.as_str()) {
            continue;
        }
        if !frame.is_some_and(|f| same_frame(f, p)) {
            marked = None;
            attacked.clear();
        }
        frame = Some(p);
        match name.as_str() {
            "sethostilelength" => marked = Some(r.entity),
            "client_setjustattacked" => {
                attacked.remove(&r.entity);
                attacked.extend(marked.take().map(|by| (r.entity, by)));
            }
            _ => out.extend(p.decoded.as_ref().map(Arc::as_ptr).zip(attacked.remove(&r.entity))),
        }
    }
    out
}

fn same_frame(a: &Pkt, b: &Pkt) -> bool {
    match (a.send_time, b.send_time) {
        (Some(x), Some(y)) => x == y,
        _ => b.t - a.t <= SAME_FRAME,
    }
}

fn member_hits(g: &Group, m: &Member, names: &Names, killers: &HashMap<u64, String>, by: &HashMap<*const Packet, u64>) -> Vec<NpcHit> {
    let s = &m.plan.session;
    let mut seen: HashMap<u64, [f32; 3]> = HashMap::new();
    let mut out = Vec::new();
    let mut swings: HashMap<u64, f64> = HashMap::new();
    let mut last_directional = f64::NEG_INFINITY;
    let mut unplaced: Option<usize> = None;
    let mut health = Health::default();
    for p in s.packets.iter().filter(|p| p.dir == Direction::ServerToClient && p.t <= m.life.end) {
        match p.packet(){
            Some(Packet::Entities(e)) => {
                let (Some(n), Some(b)) = (&e.entity.base_networkable, e.entity.base_entity.as_deref()) else { continue };
                if killers.contains_key(&n.uid.0) || Some(n.uid.0) == s.own_id {
                    seen.insert(n.uid.0, [b.pos.x, b.pos.y, b.pos.z]);
                }
            }
            Some(Packet::EntityPosition(e)) => {
                if let Some(v) = seen.get_mut(&e.id) {
                    *v = [e.position.x, e.position.y, e.position.z];
                }
            }
            Some(Packet::RpcMessage(r))
                if names.get(r.name_id) == "signalfromserverex"
                    && killers.contains_key(&r.entity)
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
                let Some(&own) = s.own_id.and_then(|o| seen.get(&o)) else { continue };
                let striker = swings
                    .iter()
                    .filter(|&(u, &t)| p.t - t <= STRIKE_WINDOW && seen.get(u).is_some_and(|&v| dist(v, own) <= STRIKER_RANGE))
                    .max_by(|a, b| a.1.total_cmp(b.1).then(b.0.cmp(a.0)))
                    .map(|(&u, _)| u);
                let Some(npc) = striker else { continue };
                swings.remove(&npc);
                let t = m.unix(p.t) - g.origin();
                let killer = killers.get(&npc).cloned();
                out.push(NpcHit { t, userid: s.userid, npc, point_start: seen[&npc], damage_type: SLASH, damage: IMMORTAL_STRIKE, impact: None, killer });
            }
            Some(Packet::Effect(fx)) if Some(fx.0.entity.0) == s.own_id && names.get(fx.0.pooledstringid).contains(FLESH_FX) => {
                let hit = unplaced.take().filter(|_| p.t - last_directional <= SAME_FRAME).and_then(|i| out.get_mut(i));
                if let Some(h) = hit {
                    h.impact = Some([fx.0.origin.x, fx.0.origin.y, fx.0.origin.z]);
                }
            }
            Some(Packet::RpcMessage(r)) if names.get(r.name_id) == "updatemetabolism" && Some(r.entity) == s.own_id => {
                health.sent(p.t, &r.args);
            }
            Some(Packet::RpcMessage(r))
                if names.get(r.name_id) == "directionaldamage" && Some(r.entity) == s.own_id && p.t > m.life.finish_loading =>
            {
                last_directional = p.t;
                unplaced = None;
                let mut rd = NetReader::new(&r.args);
                let (Ok(x), Ok(y), Ok(z), Ok(kind), Ok(amount)) = (rd.f32(), rd.f32(), rd.f32(), rd.i32(), rd.i32()) else { continue };
                let initiator = p.decoded.as_ref().and_then(|d| by.get(&Arc::as_ptr(d)));
                if let Some((&npc, killer)) = initiator.and_then(|u| killers.get_key_value(u)) {
                    let t = m.unix(p.t) - g.origin();
                    let killer = Some(killer.clone());
                    out.push(NpcHit { t, userid: s.userid, npc, point_start: [x, y, z], damage_type: kind as usize, damage: health.damage(p.t, amount as f32), impact: None, killer });
                    unplaced = (kind as usize == BULLET).then(|| out.len() - 1);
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
        NpcHit { t, userid, npc: 2650, point_start: [0.0; 3], damage_type, damage: 16.0, impact: None, killer: None }
    }

    fn bite(t: f64, userid: u64, damage_type: usize) -> Bite {
        Bite { t, attacker: 2695, target: 0, userid, damage: 35.0, damage_type, pos: None, victim: 0 }
    }

    const HOSTILE: u32 = 1;
    const ATTACKED: u32 = 2;
    const DAMAGE: u32 = 3;

    fn rpc(send_time: f32, entity: u64, name_id: u32) -> Pkt {
        let packet = Packet::RpcMessage(Box::new(rsf_net::RpcMessage { entity, name_id, args: Vec::new() }));
        Pkt { t: f64::from(send_time), dir: Direction::ServerToClient, ty: String::new(), len: 0, raw: Vec::new(), decoded: Some(Arc::new(packet)), shared: false, label: String::new(), unheard: false, frame_t: None, frame_time: None, frame_stamped: false, send_time: Some(send_time), conn: 0 }
    }

    /// sja2-flamepin s10: fireball hits beside a SAM site; `BaseCombatEntity.Hurt` marks only a BasePlayer attacker.
    #[test]
    fn a_hit_is_its_recorded_initiators() {
        let (npc, me, other, wolf) = (50, 7, 8, 90);
        let names = Names::from_pairs([(HOSTILE, "sethostilelength"), (ATTACKED, "client_setjustattacked"), (DAMAGE, "directionaldamage")].map(|(i, n)| (i, n.to_owned())));
        let packets = [
            // The NPC's shot, then a fireball on both players in its frame.
            rpc(1.0, npc, HOSTILE), rpc(1.0, me, ATTACKED), rpc(1.0, me, DAMAGE),
            rpc(1.0, me, ATTACKED), rpc(1.0, me, DAMAGE), rpc(1.0, other, ATTACKED), rpc(1.0, other, DAMAGE),
            // The NPC hits an animal, then fire hits the player.
            rpc(2.0, npc, HOSTILE), rpc(2.0, wolf, ATTACKED), rpc(2.0, me, ATTACKED), rpc(2.0, me, DAMAGE),
            // A record of an earlier frame.
            rpc(3.0, npc, HOSTILE), rpc(3.1, me, ATTACKED), rpc(3.1, me, DAMAGE),
        ];
        let by = initiators(&packets, &names);
        let hits = packets.iter().filter(|p| matches!(p.packet(), Some(Packet::RpcMessage(r)) if r.name_id == DAMAGE));
        let got: Vec<_> = hits.map(|p| p.decoded.as_ref().and_then(|d| by.get(&Arc::as_ptr(d))).copied()).collect();
        assert_eq!(got, [Some(npc), None, None, None, None]);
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

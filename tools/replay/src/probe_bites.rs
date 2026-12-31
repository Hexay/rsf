//! Animal bites on non-players and animals eating corpses, from vanilla's `probe.jsonl`
//! (`HitInfo.Init`): exact time, pair and damage, including fights no replayed player saw —
//! `Client_SetJustAttacked` reaches only the target's network group, so the wire (animals.rs)
//! misses those. With the probes beside the capture they replace the wire's bites, the players'
//! too: the wire has none before a player's FinishLoading, guesses the attacker, and carries the
//! damage after protection. Which wire hits stay: docs/server/ANIMALS.md `bites[]`.

use serde_json::Value;

use crate::animals::{BITE, Bite};
use crate::probes::{Rec, player_users};

/// `DamageType.Generic`.
pub const GENERIC: usize = 0;
/// `DamageType.Blunt`.
const BLUNT: usize = 11;
/// `State_EatFood.damageToCorpsesPerLoop`.
pub const EAT_DAMAGE: f32 = 2.5;

/// Whether the capture probed `HitInfo.Init` at all; older probe sets (siege-wire) didn't, and
/// their wire bites must stay.
pub fn probed(recs: &[Rec]) -> bool {
    recs.iter().any(|r| r.f == "HitInfo.Init")
}

fn f32_bits(v: &Value) -> Option<f32> {
    let hex = v.as_str()?.strip_prefix("0x")?;
    u32::from_str_radix(hex, 16).ok().map(f32::from_bits)
}

fn vec3(v: &Value) -> Option<[f32; 3]> {
    let a = v.as_array()?;
    Some([f32_bits(a.first()?)?, f32_bits(a.get(1)?)?, f32_bits(a.get(2)?)?])
}

/// Each `HitInfo.Init` after `save` (`save_gap::save_unix`: the start save holds the earlier ones'
/// damage), else at or after `origin` (attacker 0: none), sorted by time. One on a real player (a
/// SteamID's, not an NPC's) by a non-player comes as target 0 with its userid; other hits on
/// players are skipped.
fn hits(recs: &[Rec], origin: f64, save: Option<f64>) -> Vec<Bite> {
    let players = player_users(recs);
    let mut out: Vec<Bite> = recs
        .iter()
        .filter(|r| r.f == "HitInfo.Init" && (r.t >= origin || save.is_some_and(|s| r.t > s)))
        .filter_map(|r| {
            let id = |k: &str| r.v.get(k).and_then(Value::as_u64);
            let attacker = id("attacker").unwrap_or(0);
            let (target, userid) = match players.get(&id("target")?) {
                None => (id("target")?, 0),
                Some(&u) if u > u64::from(u32::MAX) && !players.contains_key(&attacker) => (0, u),
                Some(_) => return None,
            };
            Some(Bite {
                t: r.t - origin,
                attacker,
                target,
                userid,
                damage: f32_bits(r.v.get("damageAmount")?)?,
                damage_type: r.v.get("type").and_then(Value::as_u64)? as usize,
                pos: r.v.get("vhitPosition").and_then(vec3),
                victim: if userid != 0 { id("target")? } else { 0 },
            })
        })
        .collect();
    out.sort_by(|a, b| a.t.total_cmp(&b.t));
    out
}

/// The damage types [`bites`] covers: the wire's own hits of other types (an NPC's bullets
/// near a player) still come from the wire.
pub fn covers(damage_type: usize) -> bool {
    matches!(damage_type, BITE | BLUNT)
}

/// `origin`: the pins' clock origin (unix seconds, the probes' clock). Bites, and the Blunt
/// `State_AnimalBite` hits some species deal (15 a hit in hunt-2).
pub fn bites(recs: &[Rec], origin: f64, save: Option<f64>) -> Vec<Bite> {
    let mut out = hits(recs, origin, save);
    out.retain(|b| b.attacker != 0 && covers(b.damage_type));
    for b in out.iter_mut().filter(|b| b.userid == 0) {
        b.pos = None;
    }
    out
}

/// `State_EatFood`'s `baseCorpse.Hurt(2.5f)` (no attacker, `Generic`) as bites with attacker 0.
/// Other attacker-less 2.5 Generic hurts would pin too; the server skips non-corpses.
pub fn eats(recs: &[Rec], origin: f64, save: Option<f64>) -> Vec<Bite> {
    let mut out = hits(recs, origin, save);
    out.retain(|b| b.userid == 0 && b.attacker == 0 && b.damage_type == GENERIC && b.damage == EAT_DAMAGE);
    out
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn hit(t: f64) -> Rec {
        let v = json!({"attacker": 29047, "target": 35214, "type": 14, "damageAmount": "0x41400000"});
        serde_json::from_value(json!({"t": t, "seq": 0, "fn": "HitInfo.Init", "v": v})).unwrap_or_else(|e| panic!("{e}"))
    }

    #[test]
    fn a_bite_between_the_start_save_and_the_window_lands_too() {
        let recs = [hit(100.0), hit(100.5), hit(101.5)];
        let at = |save| bites(&recs, 101.0, save).iter().map(|b| b.t).collect::<Vec<_>>();
        assert_eq!(at(Some(100.0)), [-0.5, 0.5], "the save holds the first");
        assert_eq!(at(None), [0.5]);
    }
}

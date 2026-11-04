//! Animal bites on non-players and animals eating corpses, from vanilla's `probe.jsonl`
//! (`HitInfo.Init`): exact time, pair and damage, including fights no replayed player saw —
//! `Client_SetJustAttacked` reaches only the target's network group, so the wire (animals.rs)
//! misses those. With the probes beside the capture they replace the wire's animal-on-animal bites.

use std::collections::HashSet;

use serde_json::Value;

use crate::animals::{BITE, Bite};
use crate::probes::Rec;

/// `DamageType.Generic`.
const GENERIC: usize = 0;
/// `DamageType.Blunt`.
const BLUNT: usize = 11;
/// `State_EatFood.damageToCorpsesPerLoop`.
const EAT_DAMAGE: f32 = 2.5;

fn f32_bits(v: &Value) -> Option<f32> {
    let hex = v.as_str()?.strip_prefix("0x")?;
    u32::from_str_radix(hex, 16).ok().map(f32::from_bits)
}

fn vec3(v: &Value) -> Option<[f32; 3]> {
    let a = v.as_array()?;
    Some([f32_bits(a.first()?)?, f32_bits(a.get(1)?)?, f32_bits(a.get(2)?)?])
}

/// Each `HitInfo.Init` on a non-player at or after `origin` (attacker 0: none), sorted by time.
fn hits_on_non_players(recs: &[Rec], origin: f64) -> Vec<Bite> {
    let players: HashSet<u64> = recs
        .iter()
        .filter(|r| r.user.is_some() && r.f.starts_with("BasePlayer."))
        .filter_map(|r| r.ent)
        .collect();
    let mut out: Vec<Bite> = recs
        .iter()
        .filter(|r| r.f == "HitInfo.Init" && r.t >= origin)
        .filter_map(|r| {
            let id = |k: &str| r.v.get(k).and_then(Value::as_u64);
            let target = id("target").filter(|t| !players.contains(t))?;
            Some(Bite {
                t: r.t - origin,
                attacker: id("attacker").unwrap_or(0),
                target,
                userid: 0,
                damage: f32_bits(r.v.get("damageAmount")?)?,
                damage_type: r.v.get("type").and_then(Value::as_u64)? as usize,
                pos: r.v.get("vhitPosition").and_then(vec3),
            })
        })
        .collect();
    out.sort_by(|a, b| a.t.total_cmp(&b.t));
    out
}

/// `origin`: the pins' clock origin (unix seconds, the probes' clock). Bites, and the Blunt
/// `State_AnimalBite` hits some species deal (15 a hit in hunt-2).
pub fn bites(recs: &[Rec], origin: f64) -> Vec<Bite> {
    let mut out = hits_on_non_players(recs, origin);
    out.retain(|b| b.attacker != 0 && matches!(b.damage_type, BITE | BLUNT));
    for b in &mut out {
        b.pos = None;
    }
    out
}

/// `State_EatFood`'s `baseCorpse.Hurt(2.5f)` (no attacker, `Generic`) as bites with attacker 0.
/// Other attacker-less 2.5 Generic hurts would pin too; the server skips non-corpses.
pub fn eats(recs: &[Rec], origin: f64) -> Vec<Bite> {
    let mut out = hits_on_non_players(recs, origin);
    out.retain(|b| b.attacker == 0 && b.damage_type == GENERIC && b.damage == EAT_DAMAGE);
    out
}

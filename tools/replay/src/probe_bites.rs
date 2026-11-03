//! Animal bites on non-players from vanilla's `probe.jsonl` (`HitInfo.Init` of `DamageType.Bite`
//! with an attacker): exact time, pair and damage, including fights no replayed player saw —
//! `Client_SetJustAttacked` reaches only the target's network group, so the wire (animals.rs)
//! misses those. With the probes beside the capture they replace the wire's animal-on-animal bites.

use std::collections::HashSet;

use serde_json::Value;

use crate::animals::{BITE, Bite};
use crate::probes::Rec;

fn f32_bits(v: &Value) -> Option<f32> {
    let hex = v.as_str()?.strip_prefix("0x")?;
    u32::from_str_radix(hex, 16).ok().map(f32::from_bits)
}

/// `origin`: the pins' clock origin (unix seconds, the probes' clock).
pub fn bites(recs: &[Rec], origin: f64) -> Vec<Bite> {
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
            let (attacker, target) = (id("attacker")?, id("target")?);
            if r.v.get("type").and_then(Value::as_u64)? as usize != BITE || players.contains(&target) {
                return None;
            }
            let damage = f32_bits(r.v.get("damageAmount")?)?;
            Some(Bite { t: r.t - origin, attacker, target, userid: 0, damage, damage_type: BITE })
        })
        .collect();
    out.sort_by(|a, b| a.t.total_cmp(&b.t));
    out
}

//! NPC hits on players the wire's `DirectionalDamage` (`npc_hits.rs`) missed, from vanilla's
//! `probe.jsonl`: each `BasePlayer.Hurt` on a real player whose `MarkHostileFor` names a
//! player-type NPC. The wire misses a sleeper after its owner left (hunt-13 s32) and a shooter
//! never networked to the target (s9: a junkpile scientist out of its network group).

use std::collections::HashMap;

use serde_json::Value;

use crate::npc_hits::NpcHit;
use crate::probes::{Rec, player_users};

/// A wire hit this close to a probed one (same user) is that hit; an m92's shots are 0.12 s apart.
const SAME_SHOT: f64 = 0.06;
/// `DamageType.Explosion`.
const EXPLOSION: u64 = 16;

fn f32_bits(v: &Value) -> Option<f32> {
    let hex = v.as_str()?.strip_prefix("0x")?;
    u32::from_str_radix(hex, 16).ok().map(f32::from_bits)
}

/// `origin`: the pins' clock origin (unix s). `killers`: the death-line name of every player-type
/// NPC the wire showed, by net id — only their hits pin (sentries run in ours, bites are animals.rs').
pub fn hits(recs: &[Rec], origin: f64, killers: &HashMap<u64, String>) -> Vec<NpcHit> {
    let players = player_users(recs);
    let real = |ent: u64| players.get(&ent).copied().filter(|&u| u > u64::from(u32::MAX));
    let mut out = Vec::new();
    for (i, r) in recs.iter().enumerate() {
        if r.f != "BasePlayer.Hurt" || r.t < origin {
            continue;
        }
        let Some(userid) = r.ent.and_then(real) else { continue };
        // The call's own records: deeper than it, until the stack unwinds (cap markers carry no depth).
        let body = recs[i + 1..].iter().filter(|c| !c.capped).take_while(|c| c.depth > r.depth);
        let (mut scaled, mut damage, mut kind, mut npc) = (false, None, None, None);
        for c in body.filter(|c| c.depth == r.depth + 1) {
            match c.f.as_str() {
                "BasePlayer.ScaleDamage" => scaled = true,
                "Rust.DamageTypeList.Total" if scaled && damage.is_none() => damage = c.v.get("ret").and_then(f32_bits),
                "Rust.DamageTypeList.GetMajorityDamageType" if kind.is_none() => kind = c.v.get("ret").and_then(Value::as_u64),
                "BasePlayer.MarkHostileFor" => npc = c.ent.filter(|a| killers.contains_key(a)),
                _ => {}
            }
        }
        // A blast is the pinned throw's, which goes off in ours (`npc_hits::drop_thrown`).
        let (Some(npc), Some(damage), Some(kind)) = (npc, damage, kind.filter(|&k| k != EXPLOSION)) else { continue };
        let killer = killers.get(&npc).cloned();
        out.push(NpcHit { t: r.t - origin, userid, npc, point_start: [0.0; 3], damage_type: kind as usize, damage, killer });
    }
    out
}

/// Adds to `pins["npc_hits"]` (the wire's) each probed hit no wire hit stands for.
pub fn pin(pins: &mut Value, recs: &[Rec], origin: f64, killers: &HashMap<u64, String>) {
    let Some(wire) = pins["npc_hits"].as_array_mut() else { return };
    let seen = |h: &NpcHit, w: &Value| w["userid"].as_u64() == Some(h.userid) && w["t"].as_f64().is_some_and(|t| (t - h.t).abs() < SAME_SHOT);
    let missed: Vec<Value> = hits(recs, origin, killers)
        .into_iter()
        .filter(|h| !wire.iter().any(|w| seen(h, w)))
        .filter_map(|h| serde_json::to_value(h).ok())
        .collect();
    wire.extend(missed);
    wire.sort_by(|a, b| a["t"].as_f64().unwrap_or(0.0).total_cmp(&b["t"].as_f64().unwrap_or(0.0)));
}

#[cfg(test)]
mod tests {
    use super::*;

    const USER: u64 = 76561190000000000;

    fn rec(seq: u64, t: f64, f: &str, ent: Option<u64>, depth: u32, v: Value) -> Rec {
        let mut j = serde_json::json!({ "t": t, "seq": seq, "fn": f, "depth": depth, "v": v });
        if let Some(e) = ent {
            j["ent"] = e.into();
            j["user"] = if e == 7 { USER.into() } else { 35u64.into() };
        }
        serde_json::from_value(j).unwrap()
    }

    /// hunt-13 s32: a scientist (24115) shoots a sleeper — post-ScaleDamage total, majority type.
    fn hurt(t: f64) -> Vec<Rec> {
        let bits = |x: f32| Value::from(format!("0x{:08x}", x.to_bits()));
        vec![
            rec(1, t, "BasePlayer.OnAttacked", Some(7), 0, serde_json::json!({})),
            rec(2, t, "BasePlayer.Hurt", Some(7), 1, serde_json::json!({})),
            rec(3, t, "Rust.DamageTypeList.Total", None, 2, serde_json::json!({ "ret": bits(9.0) })),
            serde_json::from_value(serde_json::json!({ "t": t, "seq": 3, "fn": "Item.Remove", "capped": true })).unwrap(),
            rec(4, t, "BasePlayer.ScaleDamage", Some(7), 2, serde_json::json!({})),
            rec(5, t, "Rust.DamageTypeList.Total", None, 2, serde_json::json!({ "ret": bits(4.8) })),
            rec(6, t, "Rust.DamageTypeList.GetMajorityDamageType", None, 2, serde_json::json!({ "ret": 9 })),
            rec(7, t, "BasePlayer.MarkHostileFor", Some(24115), 2, serde_json::json!({})),
        ]
    }

    #[test]
    fn a_hit_the_wire_missed_pins_once() {
        let recs = hurt(100.0);
        let killers = HashMap::from([(24115, "Scientist (35)".to_string())]);
        let mut pins = serde_json::json!({ "npc_hits": [] });
        pin(&mut pins, &recs, 90.0, &killers);
        let h = &pins["npc_hits"][0];
        assert_eq!((h["t"].as_f64(), h["userid"].as_u64(), h["npc"].as_u64()), (Some(10.0), Some(USER), Some(24115)));
        assert_eq!((h["damage"].as_f64(), h["damage_type"].as_u64()), (Some(4.8f32 as f64), Some(9)));
        assert_eq!(h["killer"], "Scientist (35)");
        let mut pins = serde_json::json!({ "npc_hits": [{ "t": 10.02, "userid": USER }] });
        pin(&mut pins, &recs, 90.0, &killers);
        assert_eq!(pins["npc_hits"].as_array().unwrap().len(), 1, "the wire's DirectionalDamage has it");
        assert!(hits(&recs, 90.0, &HashMap::new()).is_empty(), "no player-type NPC: a sentry or an animal");
    }
}

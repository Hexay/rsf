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
        out.push(NpcHit { t: r.t - origin, userid, npc, point_start: [0.0; 3], damage_type: kind as usize, damage, impact: None, killer });
    }
    out
}

/// Adds to `pins["npc_hits"]` (the wire's) each probed hit no wire hit stands for, and drops the
/// wire "bite" of the same type an animal near the shot was credited with (hunt-15 s23: a Tunnel
/// Dweller's bullets beside a wolf landed twice).
pub fn pin(pins: &mut Value, recs: &[Rec], origin: f64, killers: &HashMap<u64, String>) {
    let seen = |h: &NpcHit, w: &Value| w["userid"].as_u64() == Some(h.userid) && w["t"].as_f64().is_some_and(|t| (t - h.t).abs() < SAME_SHOT);
    let hits = hits(recs, origin, killers);
    if let Some(bites) = pins["animals"]["bites"].as_array_mut() {
        let shot = |b: &Value| hits.iter().any(|h| seen(h, b) && b["damage_type"].as_u64() == Some(h.damage_type as u64));
        bites.retain(|b| !shot(b));
    }
    let Some(wire) = pins["npc_hits"].as_array_mut() else { return };
    // The wire's DirectionalDamage amount is whole hp (hunt-16 s4: a scarecrow's 4.8 Slash as 5).
    for w in wire.iter_mut() {
        if let Some(h) = hits.iter().find(|h| seen(h, w) && w["damage_type"].as_u64() == Some(h.damage_type as u64)) {
            w["damage"] = serde_json::json!(h.damage);
        }
    }
    let missed: Vec<Value> = hits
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

    fn rec(line: &str) -> Result<Rec, String> {
        serde_json::from_str(line).map_err(|e| e.to_string())
    }

    /// hunt-13 s32: a scientist (24115) shoots player 7 — post-ScaleDamage total (4.8), majority
    /// type; a cap marker mid-call.
    fn hurt() -> Result<Vec<Rec>, String> {
        [
            r#"{"t":100,"seq":1,"fn":"BasePlayer.OnAttacked","ent":7,"user":76561190000000000,"depth":0}"#,
            r#"{"t":100,"seq":2,"fn":"BasePlayer.Hurt","ent":7,"user":76561190000000000,"depth":1}"#,
            r#"{"t":100,"seq":3,"fn":"Rust.DamageTypeList.Total","depth":2,"v":{"ret":"0x41100000"}}"#,
            r#"{"t":100,"seq":4,"fn":"Item.Remove","capped":true}"#,
            r#"{"t":100,"seq":5,"fn":"BasePlayer.ScaleDamage","ent":7,"user":76561190000000000,"depth":2}"#,
            r#"{"t":100,"seq":6,"fn":"Rust.DamageTypeList.Total","depth":2,"v":{"ret":"0x4099999a"}}"#,
            r#"{"t":100,"seq":7,"fn":"Rust.DamageTypeList.GetMajorityDamageType","depth":2,"v":{"ret":9}}"#,
            r#"{"t":100,"seq":8,"fn":"BasePlayer.MarkHostileFor","ent":24115,"user":35,"depth":2}"#,
        ]
        .into_iter()
        .map(rec)
        .collect()
    }

    #[test]
    fn a_hit_the_wire_missed_pins_once() -> Result<(), String> {
        let recs = hurt()?;
        let killers = HashMap::from([(24115, "Scientist (35)".to_string())]);
        let mut pins = serde_json::json!({ "npc_hits": [] });
        pin(&mut pins, &recs, 90.0, &killers);
        let h = &pins["npc_hits"][0];
        assert_eq!((h["t"].as_f64(), h["userid"].as_u64(), h["npc"].as_u64()), (Some(10.0), Some(USER), Some(24115)));
        assert_eq!((h["damage"].as_f64(), h["damage_type"].as_u64()), (Some(f64::from(4.8f32)), Some(9)));
        assert_eq!(h["killer"], "Scientist (35)");
        let mut pins = serde_json::json!({ "npc_hits": [{ "t": 10.02, "userid": USER }] });
        pin(&mut pins, &recs, 90.0, &killers);
        assert_eq!(pins["npc_hits"].as_array().map(Vec::len), Some(1), "the wire's DirectionalDamage has it");
        let mut pins = serde_json::json!({ "npc_hits": [{ "t": 10.02, "userid": USER, "damage_type": 9, "damage": 5.0 }] });
        pin(&mut pins, &recs, 90.0, &killers);
        assert_eq!(pins["npc_hits"][0]["damage"].as_f64(), Some(f64::from(4.8f32)), "the probe's exact amount");
        assert!(hits(&recs, 90.0, &HashMap::new()).is_empty(), "no player-type NPC: a sentry or an animal");
        Ok(())
    }

    /// hunt-15 s23: a Tunnel Dweller's bullet beside a wolf, credited to the wolf as a wire bite.
    #[test]
    fn a_probed_shot_replaces_the_wire_bite_an_animal_was_credited_with() -> Result<(), String> {
        let killers = HashMap::from([(24115, "Scientist (35)".to_string())]);
        let bite = |t: f64, ty: u64| serde_json::json!({ "t": t, "userid": USER, "attacker": 26468, "damage_type": ty });
        let mut pins = serde_json::json!({ "npc_hits": [], "animals": { "bites": [bite(10.0003, 9), bite(10.01, 14)] } });
        pin(&mut pins, &hurt()?, 90.0, &killers);
        assert_eq!(pins["animals"]["bites"], serde_json::json!([bite(10.01, 14)]), "the real bite stays");
        assert_eq!(pins["npc_hits"].as_array().map(Vec::len), Some(1));
        Ok(())
    }
}

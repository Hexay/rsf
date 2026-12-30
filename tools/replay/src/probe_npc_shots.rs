//! rsf.pins `npc_shots` (rsf_server::npc::shots): each `BaseProjectile.ServerUse` shot in vanilla's
//! `probe.jsonl` — its `CreateProjectileEffectClientside` with `forceClientsideEffects` — with the
//! entities it hit (`DoHitNotify`; the point from the hit's `IsVisible(eyes, hit.point, 300)`) and
//! their damage scale (`ScaleAll` right after `Projectile.CalculateDamage`).

use std::collections::HashMap;

use serde::Serialize;
use serde_json::Value;

use crate::npc_hits::{BULLET, FLESH_FX, IMMORTAL_STRIKE, NpcHit, SLASH};
use crate::probes::{Rec, player_users};

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Hit {
    pub ent: u64,
    /// `hit.point`, when its `IsVisible` was probed.
    pub point: Option<[f32; 3]>,
    /// `Hurt`'s `IsImmortalTo` (the hit's first): the player took no damage, so the wire has no `DirectionalDamage`.
    #[serde(skip)]
    pub immortal: Option<bool>,
    /// `HitPositionLocal`, from the hit's Flesh `ImpactEffect`.
    #[serde(skip)]
    pub local: Option<[f32; 3]>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Shot {
    pub t: f64,
    pub gun: u64,
    pub prefab: String,
    pub pos: [f32; 3],
    pub velocity: [f32; 3],
    pub seed: i64,
    pub distance: f32,
    /// The trace's origin (the hits' `IsVisible` position).
    pub eyes: Option<[f32; 3]>,
    /// `pos` is `eyes + dir × 6` (a mounted owner); for a shot whose eyes went unprobed.
    pub mounted: Option<bool>,
    pub scale: Option<f32>,
    pub hits: Vec<Hit>,
}

/// `ServerUse`'s trace length, as its `IsVisible` gets it.
const RANGE: f32 = 300.0;

fn f32_bits(v: &Value) -> Option<f32> {
    let hex = v.as_str()?.strip_prefix("0x")?;
    u32::from_str_radix(hex, 16).ok().map(f32::from_bits)
}

fn vec3(v: Option<&Value>) -> Option<[f32; 3]> {
    let a = v?.as_array()?;
    Some([f32_bits(a.first()?)?, f32_bits(a.get(1)?)?, f32_bits(a.get(2)?)?])
}

/// What one shot's records before its effect gathered.
#[derive(Default)]
struct Pending {
    calc: bool,
    /// `CalculateDamage`s not yet followed by their hit's `DoHitNotify` (`ProcessHit`): a
    /// `DoHitNotify` without one is another attack in the frame (hunt-12 s12: a spear stab).
    armed: u32,
    scale: Option<f32>,
    eyes: Option<[f32; 3]>,
    hits: Vec<Hit>,
    /// `IsVisible` points by entity, in order.
    points: Vec<(u64, [f32; 3])>,
}

impl Pending {
    fn take(&mut self, r: &Rec) {
        match r.f.as_str() {
            "Projectile.CalculateDamage" => {
                self.calc = true;
                self.armed += 1;
            }
            "Rust.DamageTypeList.ScaleAll" if self.calc => {
                self.scale = self.scale.or(r.v.get("amount").and_then(f32_bits));
                self.calc = false;
            }
            "BaseEntity.IsVisible" if r.v.get("maxDistance").and_then(f32_bits) == Some(RANGE) && r.v.get("ret").and_then(Value::as_bool) == Some(true) => {
                let (Some(ent), Some(point)) = (r.ent, vec3(r.v.get("target"))) else { return };
                self.eyes = self.eyes.or(vec3(r.v.get("position")));
                self.points.push((ent, point));
            }
            "BaseCombatEntity.DoHitNotify" if self.armed > 0 => {
                let Some(ent) = r.ent else { return };
                self.armed -= 1;
                let point = self.points.iter().position(|p| p.0 == ent).map(|i| self.points.remove(i).1);
                self.hits.push(Hit { ent, point, immortal: None, local: None });
            }
            "BasePlayer.IsImmortalTo" => {
                if let Some(h) = self.hits.last_mut().filter(|h| Some(h.ent) == r.ent && h.immortal.is_none()) {
                    h.immortal = r.v.get("ret").and_then(Value::as_bool);
                }
            }
            "Effect+server.Run" if r.v.get("strName").and_then(Value::as_str).is_some_and(|s| s.contains(FLESH_FX)) => {
                let on = r.v.get("ent").and_then(Value::as_u64);
                if let Some(h) = self.hits.last_mut().filter(|h| Some(h.ent) == on) {
                    h.local = h.local.or(vec3(r.v.get("posLocal")));
                }
            }
            _ => {}
        }
    }
}

fn shot(r: &Rec, origin: f64, p: Pending) -> Option<Shot> {
    if r.v.get("forceClientsideEffects").and_then(Value::as_bool) != Some(true) || r.t < origin {
        return None;
    }
    let pos = vec3(r.v.get("pos"))?;
    let mounted = p.eyes.map(|e| (0..3).map(|i| (pos[i] - e[i]).powi(2)).sum::<f32>() > 1.0);
    Some(Shot {
        t: r.t - origin,
        gun: r.ent?,
        prefab: r.v.get("prefabName")?.as_str()?.to_string(),
        pos,
        mounted,
        velocity: vec3(r.v.get("velocity"))?,
        seed: r.v.get("seed")?.as_i64()?,
        distance: r.v.get("distanceOverride").and_then(f32_bits).unwrap_or(0.0),
        eyes: p.eyes,
        scale: p.scale,
        hits: p.hits,
    })
}

/// Without the gun's ammo record, a shot's records are those within this of its effect.
const SAME_CALL: f64 = 0.01;
const EFFECT: &str = "BaseProjectile.CreateProjectileEffectClientside";
const AMMO: &str = "BaseProjectile.ModifyAmmoCount";
/// `ServerUse`'s first probed calls on the gun: the shot's records start at the last of them.
const SHOT_START: [&str; 2] = ["AttackEntity.HasAttackCooldown", AMMO];

/// The index in `recs` (up to the shot's effect `r`) its records start at, after the previous effect. `ServerUse`
/// takes the round and plays the effect in one call, however long that took.
fn call_start(recs: &[&Rec], r: &Rec) -> usize {
    let after = recs.iter().rposition(|c| c.f == EFFECT).map_or(0, |j| j + 1);
    let start = recs[after..].iter().rposition(|c| SHOT_START.contains(&c.f.as_str()) && c.ent == r.ent).map(|j| after + j);
    let shot = |j: &usize| recs[*j].f == AMMO && recs[*j].v.get("amount").and_then(Value::as_i64).is_some_and(|n| n < 0);
    start.filter(shot).unwrap_or_else(|| {
        let near = recs.iter().rposition(|c| c.t < r.t - SAME_CALL).map_or(0, |j| j + 1);
        start.unwrap_or(0).max(near).max(after)
    })
}

pub fn shots(recs: &[Rec], origin: f64) -> Vec<Shot> {
    let recs: Vec<&Rec> = recs.iter().filter(|r| !r.capped).collect();
    let mut out = Vec::new();
    for (i, r) in recs.iter().enumerate().filter(|(_, r)| r.f == EFFECT) {
        let mut p = Pending::default();
        for c in &recs[call_start(&recs[..i], r)..i] {
            p.take(c);
        }
        out.extend(shot(r, origin, p));
    }
    fill_from_gun(&mut out);
    out
}

/// A shot whose scale or eyes went unprobed takes its gun's nearest (previous, else next).
fn fill_from_gun(shots: &mut [Shot]) {
    for pass in [false, true] {
        let mut last: HashMap<u64, (Option<f32>, Option<bool>)> = HashMap::new();
        let order: Vec<usize> = if pass { (0..shots.len()).rev().collect() } else { (0..shots.len()).collect() };
        for i in order {
            let s = &mut shots[i];
            let known = last.entry(s.gun).or_default();
            s.scale = s.scale.or(known.0);
            s.mounted = s.mounted.or(known.1);
            *known = (s.scale, s.mounted);
        }
    }
}

/// The shots' hits on real players who were immortal to them: `OnAttacked` sent `TakeDamageHit` and the flinch only.
/// TODO(exact): `PointStart` is the gun's `MuzzlePoint`, not the eyes.
fn immortal_hits(shots: &[Shot], players: &HashMap<u64, u64>) -> Vec<NpcHit> {
    let real = |ent: u64| players.get(&ent).copied().filter(|&u| u > u64::from(u32::MAX));
    let hit = |s: &Shot, h: &Hit| {
        let userid = real(h.ent).filter(|_| h.immortal == Some(true))?;
        Some(NpcHit { t: s.t, userid, npc: 0, point_start: s.eyes?, damage_type: BULLET, damage: IMMORTAL_STRIKE, impact: h.local, killer: None })
    };
    shots.iter().flat_map(|s| s.hits.iter().filter_map(move |h| hit(s, h))).collect()
}

/// `pins["npc_shots"]`, and into `pins["npc_hits"]` each hit on an immortal player, in place of the strike
/// (`npc_hits.rs`) or bite the wire's lone `TakeDamageHit` passed for.
pub fn pin(pins: &mut Value, recs: &[Rec], origin: f64) {
    let shots = shots(recs, origin);
    let immortal = immortal_hits(&shots, &player_users(recs));
    pins["npc_shots"] = serde_json::json!(shots);
    let same = |w: &Value| immortal.iter().any(|h| w["userid"].as_u64() == Some(h.userid) && w["t"].as_f64().is_some_and(|t| (t - h.t).abs() < SAME_CALL));
    if let Some(bites) = pins["animals"]["bites"].as_array_mut() {
        bites.retain(|b| b["victim"].as_u64().is_some_and(|v| v != 0) || !same(b));
    }
    let Some(hits) = pins["npc_hits"].as_array_mut() else { return };
    hits.retain(|w| w["damage_type"].as_u64() != Some(SLASH as u64) || w["damage"].as_f64() != Some(f64::from(IMMORTAL_STRIKE)) || !same(w));
    hits.extend(immortal.iter().filter_map(|h| serde_json::to_value(h).ok()));
    hits.sort_by(|a, b| a["t"].as_f64().unwrap_or(0.0).total_cmp(&b["t"].as_f64().unwrap_or(0.0)));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(line: &str) -> Result<Rec, String> {
        serde_json::from_str(line).map_err(|e| e.to_string())
    }

    /// hunt-15 s35: the scientist's m92 (24344) hits the battering ram, then misses; a player's
    /// own shot (not forced) is no NPC shot; hits before the shot's start (444) or without their
    /// `CalculateDamage` (555) are other attacks.
    #[test]
    fn a_forced_effect_is_a_shot_with_its_hits() -> Result<(), String> {
        let recs: Vec<Rec> = [
            r#"{"t":110,"seq":0,"fn":"Projectile.CalculateDamage","v":{"scale":"0x3f800000"}}"#,
            r#"{"t":110,"seq":0,"fn":"BaseCombatEntity.DoHitNotify","ent":444,"v":{}}"#,
            r#"{"t":110,"seq":0,"fn":"BaseProjectile.ModifyAmmoCount","ent":24344,"v":{"amount":-1}}"#,
            r#"{"t":110,"seq":1,"fn":"BaseEntity.IsVisible","ent":34515,"v":{"position":["0x3f800000","0x40000000","0xc0400000"],"target":["0x3f800000","0x40000000","0xc0800000"],"maxDistance":"0x43960000","ret":true}}"#,
            r#"{"t":110,"seq":2,"fn":"Projectile.CalculateDamage","v":{"scale":"0x3f800000"}}"#,
            r#"{"t":110,"seq":3,"fn":"Rust.DamageTypeList.ScaleAll","v":{"amount":"0x3e2ccccc"}}"#,
            r#"{"t":110,"seq":4,"fn":"BaseCombatEntity.DoHitNotify","ent":34515,"v":{}}"#,
            r#"{"t":110,"seq":5,"fn":"BaseCombatEntity.DoHitNotify","ent":555,"v":{}}"#,
            r#"{"t":110,"seq":5,"fn":"Projectile.CalculateDamage","v":{"scale":"0x3f800000"}}"#,
            r#"{"t":110,"seq":5,"fn":"BaseCombatEntity.DoHitNotify","ent":36082,"v":{}}"#,
            r#"{"t":110,"seq":6,"fn":"BaseEntity.IsVisible","ent":7,"v":{"position":["0x0","0x0","0x0"],"target":["0x0","0x0","0x0"],"maxDistance":"0x43960000","ret":false}}"#,
            r#"{"t":110,"seq":5,"fn":"BaseProjectile.CreateProjectileEffectClientside","ent":24344,"v":{"prefabName":"assets/prefabs/ammo/pistol/pistolbullet.prefab","pos":["0x3f800000","0x40000000","0x40400000"],"velocity":["0x43960000","0x00000000","0x00000000"],"seed":53,"silenced":false,"forceClientsideEffects":true,"distanceOverride":"0x3fbb7417"}}"#,
            r#"{"t":111,"seq":6,"fn":"BaseProjectile.CreateProjectileEffectClientside","ent":24344,"v":{"prefabName":"p","pos":["0x0","0x0","0x0"],"velocity":["0x0","0x0","0x0"],"seed":7,"forceClientsideEffects":true,"distanceOverride":"0x00000000"}}"#,
            r#"{"t":112,"seq":7,"fn":"BaseProjectile.CreateProjectileEffectClientside","ent":9,"v":{"prefabName":"p","pos":["0x0","0x0","0x0"],"velocity":["0x0","0x0","0x0"],"seed":7,"forceClientsideEffects":false}}"#,
        ]
        .into_iter()
        .map(rec)
        .collect::<Result<_, _>>()?;
        let s = shots(&recs, 100.0);
        assert_eq!(s.len(), 2);
        assert_eq!((s[0].t, s[0].gun, s[0].seed, s[0].pos), (10.0, 24344, 53, [1.0, 2.0, 3.0]));
        assert_eq!((s[0].scale, s[0].distance), (Some(f32::from_bits(0x3e2ccccc)), f32::from_bits(0x3fbb7417)));
        let hit = |ent, point| Hit { ent, point, immortal: None, local: None };
        let hits = vec![hit(34515, Some([1.0, 2.0, -4.0])), hit(36082, None)];
        assert_eq!((s[0].eyes, s[0].mounted, s[0].hits.clone()), (Some([1.0, 2.0, -3.0]), Some(true), hits), "IsVisible capped for the 2nd");
        assert!(s[1].hits.is_empty() && s[1].eyes.is_none(), "a miss, a second later");
        assert_eq!((s[1].scale, s[1].mounted), (s[0].scale, Some(true)), "the gun's");
        Ok(())
    }

    /// accept-more-v6 49.40 s: 11.4 ms between the gun's round and its effect, the hit in between; the gun's wait before it is none of it.
    #[test]
    fn a_shot_keeps_its_hit_however_long_the_call_took() -> Result<(), String> {
        let recs: Vec<Rec> = [
            r#"{"t":110.9,"seq":1,"fn":"Projectile.CalculateDamage","v":{}}"#,
            r#"{"t":110.9,"seq":2,"fn":"BaseCombatEntity.DoHitNotify","ent":444,"v":{}}"#,
            r#"{"t":111.0,"seq":3,"fn":"AttackEntity.HasAttackCooldown","ent":9,"v":{"ret":false}}"#,
            r#"{"t":111.0,"seq":4,"fn":"BaseProjectile.ModifyAmmoCount","ent":9,"v":{"amount":-1}}"#,
            r#"{"t":111.001,"seq":5,"fn":"Projectile.CalculateDamage","v":{}}"#,
            r#"{"t":111.004,"seq":6,"fn":"BaseCombatEntity.DoHitNotify","ent":7,"v":{}}"#,
            r#"{"t":111.0114,"seq":7,"fn":"BaseProjectile.CreateProjectileEffectClientside","ent":9,"v":{"prefabName":"p","pos":["0x0","0x0","0x0"],"velocity":["0x0","0x0","0x0"],"seed":7,"forceClientsideEffects":true}}"#,
        ]
        .into_iter()
        .map(rec)
        .collect::<Result<_, _>>()?;
        let hits: Vec<Vec<u64>> = shots(&recs, 100.0).iter().map(|s| s.hits.iter().map(|h| h.ent).collect()).collect();
        assert_eq!(hits, vec![vec![7]]);
        Ok(())
    }

    /// gather8-auto-s3 28.22 s: a bullet on a player its wounding made immortal; the wire has a lone `TakeDamageHit`.
    #[test]
    fn a_shot_on_an_immortal_player_is_a_hit_and_no_bite() -> Result<(), String> {
        const USER: u64 = 76561190000000000;
        let pins_for = |immortal: bool| -> Result<Value, String> {
            let is_immortal = format!(r#"{{"t":110,"seq":4,"fn":"BasePlayer.IsImmortalTo","ent":7,"user":{USER},"v":{{"ret":{immortal}}}}}"#);
            let recs: Vec<Rec> = [
                r#"{"t":110,"seq":1,"fn":"BaseEntity.IsVisible","ent":7,"v":{"position":["0x3f800000","0x40000000","0xc0400000"],"target":["0x3f800000","0x40000000","0xc0800000"],"maxDistance":"0x43960000","ret":true}}"#,
                r#"{"t":110,"seq":2,"fn":"Projectile.CalculateDamage","v":{}}"#,
                r#"{"t":110,"seq":3,"fn":"BaseCombatEntity.DoHitNotify","ent":7,"v":{}}"#,
                &is_immortal,
                r#"{"t":110,"seq":5,"fn":"BasePlayer.IsImmortalTo","ent":7,"v":{"ret":true}}"#,
                r#"{"t":110,"seq":6,"fn":"Effect+server.Run","v":{"strName":"fx/fleshbloodimpact.prefab","ent":7,"posLocal":["0x0","0x3f800000","0x0"]}}"#,
                r#"{"t":110,"seq":7,"fn":"BaseProjectile.CreateProjectileEffectClientside","ent":9,"v":{"prefabName":"p","pos":["0x0","0x0","0x0"],"velocity":["0x0","0x0","0x0"],"seed":7,"forceClientsideEffects":true}}"#,
            ]
            .into_iter()
            .map(rec)
            .collect::<Result<_, _>>()?;
            let mut pins = serde_json::json!({
                "npc_hits": [{ "t": 10.002, "userid": USER, "damage_type": SLASH, "damage": IMMORTAL_STRIKE }],
                "animals": { "bites": [{ "t": 10.002, "userid": USER }, { "t": 12.0, "userid": USER }] },
            });
            pin(&mut pins, &recs, 100.0);
            Ok(pins)
        };
        let pins = pins_for(true)?;
        let hits = pins["npc_hits"].as_array().ok_or("no hits")?;
        assert_eq!(hits.len(), 1, "the shot, not the strike");
        assert_eq!((hits[0]["damage_type"].as_u64(), hits[0]["userid"].as_u64()), (Some(BULLET as u64), Some(USER)));
        assert_eq!((&hits[0]["point_start"], &hits[0]["impact"]), (&serde_json::json!([1.0, 2.0, -3.0]), &serde_json::json!([0.0, 1.0, 0.0])));
        assert_eq!(pins["animals"]["bites"].as_array().map(Vec::len), Some(1), "the bite of another moment stays");

        let pins = pins_for(false)?;
        assert_eq!(pins["npc_hits"][0]["damage_type"].as_u64(), Some(SLASH as u64), "the hit that wounds is the wire's");
        assert_eq!(pins["animals"]["bites"].as_array().map(Vec::len), Some(2));
        Ok(())
    }
}

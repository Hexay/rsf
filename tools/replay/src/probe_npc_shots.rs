//! rsf.pins `npc_shots` (rsf_server::npc::shots): each `BaseProjectile.ServerUse` shot in vanilla's
//! `probe.jsonl` — its `CreateProjectileEffectClientside` with `forceClientsideEffects` — with the
//! entities it hit (`DoHitNotify`; the point from the hit's `IsVisible(eyes, hit.point, 300)`) and
//! their damage scale (`ScaleAll` right after `Projectile.CalculateDamage`).

use std::collections::HashMap;

use serde::Serialize;
use serde_json::Value;

use crate::probes::Rec;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Hit {
    pub ent: u64,
    /// `hit.point`, when its `IsVisible` was probed.
    pub point: Option<[f32; 3]>,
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
                self.hits.push(Hit { ent, point });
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

/// A shot's records: `ServerUse` runs in one call, so those within this of its effect, after the
/// previous effect (`IsVisible` is rate-capped, `DoHitNotify` names every hit).
const SAME_CALL: f64 = 0.01;
const EFFECT: &str = "BaseProjectile.CreateProjectileEffectClientside";
/// `ServerUse`'s first probed calls on the gun: the shot's records start at the last of them.
const SHOT_START: [&str; 2] = ["AttackEntity.HasAttackCooldown", "BaseProjectile.ModifyAmmoCount"];

pub fn shots(recs: &[Rec], origin: f64) -> Vec<Shot> {
    let recs: Vec<&Rec> = recs.iter().filter(|r| !r.capped).collect();
    let mut out = Vec::new();
    for (i, r) in recs.iter().enumerate().filter(|(_, r)| r.f == EFFECT) {
        let first = recs[..i].iter().rposition(|c| c.f == EFFECT || c.t < r.t - SAME_CALL).map_or(0, |j| j + 1);
        let first = recs[first..i].iter().rposition(|c| SHOT_START.contains(&c.f.as_str()) && c.ent == r.ent).map_or(first, |j| first + j);
        let mut p = Pending::default();
        for c in &recs[first..i] {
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

pub fn pin(pins: &mut Value, recs: &[Rec], origin: f64) {
    pins["npc_shots"] = serde_json::json!(shots(recs, origin));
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
        let hits = vec![Hit { ent: 34515, point: Some([1.0, 2.0, -4.0]) }, Hit { ent: 36082, point: None }];
        assert_eq!((s[0].eyes, s[0].mounted, s[0].hits.clone()), (Some([1.0, 2.0, -3.0]), Some(true), hits), "IsVisible capped for the 2nd");
        assert!(s[1].hits.is_empty() && s[1].eyes.is_none(), "a miss, a second later");
        assert_eq!((s[1].scale, s[1].mounted), (s[0].scale, Some(true)), "the gun's");
        Ok(())
    }
}

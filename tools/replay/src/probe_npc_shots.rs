//! rsf.pins `npc_shots` (rsf_server::npc::shots): each `BaseProjectile.ServerUse` shot in vanilla's
//! `probe.jsonl` — its `CreateProjectileEffectClientside` with `forceClientsideEffects` — with the
//! damage scale its hits took (`ScaleAll` right after `Projectile.CalculateDamage`). A shot that
//! hit nothing takes its gun's nearest probed scale and mount state.

use std::collections::HashMap;

use serde::Serialize;
use serde_json::Value;

use crate::probes::Rec;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Shot {
    pub t: f64,
    pub gun: u64,
    pub prefab: String,
    pub pos: [f32; 3],
    pub velocity: [f32; 3],
    pub seed: i64,
    pub distance: f32,
    pub scale: Option<f32>,
    /// The trace's origin (the hit's `IsVisible` position), when a hit was probed.
    pub eyes: Option<[f32; 3]>,
    /// `pos` is `eyes + dir × 6` (a mounted owner).
    pub mounted: Option<bool>,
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

fn shot(r: &Rec, origin: f64, scale: Option<f32>, eyes: Option<[f32; 3]>) -> Option<Shot> {
    if r.v.get("forceClientsideEffects").and_then(Value::as_bool) != Some(true) || r.t < origin {
        return None;
    }
    let pos = vec3(r.v.get("pos"))?;
    let mounted = eyes.map(|e| (0..3).map(|i| (pos[i] - e[i]).powi(2)).sum::<f32>() > 1.0);
    Some(Shot {
        t: r.t - origin,
        gun: r.ent?,
        prefab: r.v.get("prefabName")?.as_str()?.to_string(),
        pos,
        velocity: vec3(r.v.get("velocity"))?,
        seed: r.v.get("seed")?.as_i64()?,
        distance: r.v.get("distanceOverride").and_then(f32_bits).unwrap_or(0.0),
        scale,
        eyes,
        mounted,
    })
}

pub fn shots(recs: &[Rec], origin: f64) -> Vec<Shot> {
    let mut out = Vec::new();
    let (mut calc, mut scale, mut eyes) = (false, None, None);
    for r in recs.iter().filter(|r| !r.capped) {
        match r.f.as_str() {
            "Projectile.CalculateDamage" => calc = true,
            "Rust.DamageTypeList.ScaleAll" if calc => {
                scale = scale.or(r.v.get("amount").and_then(f32_bits));
                calc = false;
            }
            "BaseEntity.IsVisible" if r.v.get("maxDistance").and_then(f32_bits) == Some(RANGE) => {
                eyes = eyes.or(vec3(r.v.get("position")));
            }
            "BaseProjectile.CreateProjectileEffectClientside" => {
                out.extend(shot(r, origin, scale.take(), eyes.take()));
                calc = false;
            }
            _ => {}
        }
    }
    fill_from_gun(&mut out);
    out
}

/// A shot with no probed hit takes its gun's previous scale and mount state, else its next.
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
    /// own shot (not forced) is no NPC shot.
    #[test]
    fn a_forced_effect_is_a_shot_with_its_hit_scale() -> Result<(), String> {
        let recs: Vec<Rec> = [
            r#"{"t":110,"seq":1,"fn":"Projectile.CalculateDamage","v":{"scale":"0x3f800000"}}"#,
            r#"{"t":110,"seq":2,"fn":"Rust.DamageTypeList.ScaleAll","v":{"amount":"0x3e2ccccc"}}"#,
            r#"{"t":110,"seq":3,"fn":"BaseEntity.IsVisible","ent":34515,"v":{"position":["0x3f800000","0x40000000","0xc0400000"],"maxDistance":"0x43960000","ret":true}}"#,
            r#"{"t":110,"seq":3,"fn":"BaseProjectile.CreateProjectileEffectClientside","ent":24344,"v":{"prefabName":"assets/prefabs/ammo/pistol/pistolbullet.prefab","pos":["0x3f800000","0x40000000","0x40400000"],"velocity":["0x43960000","0x00000000","0x00000000"],"seed":53,"silenced":false,"forceClientsideEffects":true,"distanceOverride":"0x3fbb7417"}}"#,
            r#"{"t":111,"seq":4,"fn":"BaseProjectile.CreateProjectileEffectClientside","ent":24344,"v":{"prefabName":"p","pos":["0x0","0x0","0x0"],"velocity":["0x0","0x0","0x0"],"seed":7,"forceClientsideEffects":true,"distanceOverride":"0x00000000"}}"#,
            r#"{"t":112,"seq":5,"fn":"BaseProjectile.CreateProjectileEffectClientside","ent":9,"v":{"prefabName":"p","pos":["0x0","0x0","0x0"],"velocity":["0x0","0x0","0x0"],"seed":7,"forceClientsideEffects":false}}"#,
        ]
        .into_iter()
        .map(rec)
        .collect::<Result<_, _>>()?;
        let s = shots(&recs, 100.0);
        assert_eq!(s.len(), 2);
        assert_eq!((s[0].t, s[0].gun, s[0].seed, s[0].pos), (10.0, 24344, 53, [1.0, 2.0, 3.0]));
        assert_eq!((s[0].scale, s[0].distance), (Some(f32::from_bits(0x3e2ccccc)), f32::from_bits(0x3fbb7417)));
        assert_eq!((s[0].eyes, s[0].mounted), (Some([1.0, 2.0, -3.0]), Some(true)), "6 m behind the effect");
        assert_eq!((s[1].scale, s[1].mounted, s[1].eyes), (s[0].scale, Some(true), None), "a miss takes the gun's");
        Ok(())
    }
}

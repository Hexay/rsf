//! `BaseFirework` / `RepeatingFirework` prefab fields (entities.json).

use serde_json::Value;

#[derive(Debug, Clone, PartialEq)]
pub struct FireworkFields {
    pub fuse_length: f32,
    pub activity_length: f32,
    pub corpse_duration: f32,
    pub limit_active_count: bool,
    /// `RepeatingFirework.timeBetweenRepeats` / `maxRepeats`; `None` for a plain `BaseFirework`.
    pub repeats: Option<(f32, i32)>,
    /// `PatternFirework.MaxStars`.
    pub max_stars: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ConfettiFields {
    pub initial_blast_delay: f32,
    pub blast_cooldown: f32,
    pub damage_per_blast: f32,
    pub confetti_prefab: Option<String>,
}

pub fn parse_confetti(v: &Value, chain: &[String]) -> Option<ConfettiFields> {
    chain.iter().any(|c| c == "ConfettiCannon").then(|| ConfettiFields {
        initial_blast_delay: f(v, "InitialBlastDelay", 1.0),
        blast_cooldown: f(v, "BlastCooldown", 3.0),
        damage_per_blast: f(v, "DamagePerBlast", 3.0),
        confetti_prefab: v.get("ConfettiPrefab").and_then(Value::as_str).map(str::to_owned),
    })
}

fn f(v: &Value, key: &str, default: f32) -> f32 {
    v.get(key).and_then(Value::as_f64).map_or(default, |x| x as f32)
}

pub fn parse(v: &Value, chain: &[String]) -> Option<FireworkFields> {
    let is = |t: &str| chain.iter().any(|c| c == t);
    is("BaseFirework").then(|| FireworkFields {
        fuse_length: f(v, "fuseLength", 3.0),
        activity_length: f(v, "activityLength", 10.0),
        corpse_duration: f(v, "corpseDuration", 15.0),
        limit_active_count: v.get("limitActiveCount").and_then(Value::as_bool).unwrap_or(false),
        repeats: is("RepeatingFirework").then(|| (f(v, "timeBetweenRepeats", 1.0), f(v, "maxRepeats", 12.0) as i32)),
        max_stars: f(v, "MaxStars", 25.0) as usize,
    })
}

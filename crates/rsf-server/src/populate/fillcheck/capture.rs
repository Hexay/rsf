//! tools/tap FillTap's det-fill.jsonl, grouped into SubFill calls, their samples and tries.

use std::collections::VecDeque;
use std::path::Path;

use serde_json::Value;

use crate::spawn::population::PostSample;

pub struct Cast {
    pub y: f32,
    pub layer: u8,
    pub path: String,
    pub ent: Option<u64>,
    pub prefab: Option<u32>,
}

pub struct Try {
    pub x: f32,
    pub z: f32,
    pub h: f32,
    pub fac: Option<f32>,
    /// `None`: no cast made; `Some(None)`: it missed.
    pub cast: Option<Option<Cast>>,
    pub sphere: Option<bool>,
}

#[derive(Default)]
pub struct Sample {
    pub tries: Vec<Try>,
    pub ok: bool,
    pub fr: Vec<f32>,
    pub npc: Option<bool>,
    pub shore: Option<f32>,
    pub monument: Option<bool>,
    pub take: Option<bool>,
    pub count: Option<i32>,
    /// `TrySpawn`'s status, recorded only past the take.
    pub spawn: Option<String>,
}

pub struct Sub {
    pub f: u64,
    pub pop: String,
    pub samples: Vec<Sample>,
}

fn bits(v: &Value, k: &str) -> Option<f32> {
    v.get(k)?.as_u64().map(|b| f32::from_bits(b as u32))
}

fn cast(v: &Value) -> Option<Option<Cast>> {
    let c = v.get("cast")?;
    Some(c.is_object().then(|| Cast {
        y: bits(c, "y").unwrap_or(f32::NAN),
        layer: c["layer"].as_u64().unwrap_or(0) as u8,
        path: c["path"].as_str().unwrap_or("").to_string(),
        ent: c["ent"].as_u64(),
        prefab: c["prefab"].as_u64().map(|p| p as u32),
    }))
}

pub fn load(path: &Path) -> Result<VecDeque<Sub>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut subs = VecDeque::<Sub>::new();
    for (n, line) in text.lines().enumerate() {
        let v: Value = serde_json::from_str(line).map_err(|e| format!("{}:{}: {e}", path.display(), n + 1))?;
        let ev = v["ev"].as_str().unwrap_or("");
        if ev == "sub" {
            subs.push_back(Sub { f: v["f"].as_u64().unwrap_or(0), pop: v["pop"].as_str().unwrap_or("").to_string(), samples: Vec::new() });
            continue;
        }
        let Some(sub) = subs.back_mut() else { continue };
        if ev == "smp" {
            sub.samples.push(Sample::default());
            continue;
        }
        let Some(s) = sub.samples.last_mut() else { continue };
        // a spawn's own queries (TrySpawn's ServerInit) come after the take: not the filters'
        let filters = s.ok && s.take.is_none();
        match ev {
            "try" => s.tries.push(Try {
                x: bits(&v, "x").unwrap_or(f32::NAN),
                z: bits(&v, "z").unwrap_or(f32::NAN),
                h: bits(&v, "h").unwrap_or(f32::NAN),
                fac: bits(&v, "fac"),
                cast: cast(&v),
                sphere: v.get("sphere").and_then(Value::as_bool),
            }),
            "smp_end" => s.ok = v["ok"].as_bool().unwrap_or(false),
            "fr" if filters && s.npc.is_none() => s.fr.extend(bits(&v, "fac")),
            "npc" if filters && s.npc.is_none() => s.npc = v["r"].as_bool(),
            "shore" if filters && s.shore.is_none() => s.shore = bits(&v, "d"),
            "monument" if filters && s.monument.is_none() => s.monument = v["r"].as_bool(),
            "take" if s.ok && s.take.is_none() => s.take = v["ok"].as_bool(),
            "count" if s.take == Some(true) && s.count.is_none() => s.count = v["n"].as_i64().map(|n| n as i32),
            "spawn" if s.take == Some(true) && s.spawn.is_none() => s.spawn = v["status"].as_str().map(str::to_string),
            _ => {}
        }
    }
    Ok(subs)
}

impl Sample {
    /// Whether vanilla's filter `f` rejected it (`None`: not recorded, or the population doesn't run it).
    pub fn rejects(&self, f: PostSample, max_distance_from_water: f32) -> Option<bool> {
        match f {
            PostSample::FilterRadius => (!self.fr.is_empty()).then(|| self.fr.iter().any(|&f| f <= 0.0)),
            PostSample::Npc => self.npc,
            PostSample::Shore => self.shore.map(|d| d <= -max_distance_from_water),
            PostSample::Ok => None,
        }
    }

    /// Which of SubFill's post-sample filters rejected it (`Ok`: it reached the prefab take).
    pub fn verdict(&self) -> &'static str {
        if self.take.is_some() {
            "Ok"
        } else if self.monument == Some(true) {
            "Monument"
        } else if self.shore.is_some() {
            "Shore"
        } else if self.npc == Some(true) {
            "Npc"
        } else {
            "FilterRadius|TutorialIsland"
        }
    }
}

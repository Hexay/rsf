//! `ai-gen2-init <gen2.json> <prefabs.jsonl> <Class>... | --teams`: writes each class's FSM `InitShared`,
//! senses-tick and agent-tick records into prefabs.jsonl from truth gen2.json (tools/truth `Gen2Dump.cs`), for
//! classes no capture probed (Wolf2). Keys and encodings as a probe of those fields records them:
//! `<field>.<key>` per serialized state field, f32 hex floats, enums as ints, `AnimationClip` →
//! `.name`/`.length`, `RootMotionData` → `.name` + `.inPlaceAnimation.*` + curve key counts, the
//! team as `Senses.team.*`, the `RootMotionPlayer`'s fields as `AnimPlayer.*`. Lines of other classes
//! stay byte-identical; the class's old `"src":"gen2.json"` records are replaced in place (its team
//! line is `--teams`', as are the corpses' `HeadDispenser.SourceEntity` lines).

use serde_json::{Map, Value, json};

const SRC: &str = "gen2.json";
const CURVES: [&str; 4] = ["xMotionCurve", "yMotionCurve", "zMotionCurve", "yRotationCurve"];

fn hex(f: f64) -> Value {
    Value::String(format!("0x{:08x}", (f as f32).to_bits()))
}

/// `RustNavMeshAgent.Speeds`, `WaterAvoidance`, `Rust.DamageType`, by the fields that hold them.
fn enum_index(key: &str, name: &str) -> Option<i64> {
    const SPEEDS: [&str; 6] = ["Sneak", "Walk", "Jog", "Run", "Sprint", "FullSprint"];
    const WATER: [&str; 4] = ["None", "Avoid", "Prefer", "Refuse"];
    const DAMAGE: [&str; 29] = [
        "Generic", "Hunger", "Thirst", "Cold", "Drowned", "Heat", "Bleeding", "Poison", "Suicide", "Bullet", "Slash", "Blunt", "Fall", "Radiation", "Bite", "Stab", "Explosion", "RadiationExposure", "ColdExposure", "Decay", "ElectricShock", "Arrow", "AntiVehicle", "Collision", "Fun_Water", "BeeSting", "Paintball", "Cannon", "LAST",
    ];
    let table: &[&str] = match key {
        "speed" | "minSpeed" | "maxSpeed" | "minimumGait" => &SPEEDS,
        "waterAvoidance" => &WATER,
        "DamageType" => &DAMAGE,
        _ => return None,
    };
    table.iter().position(|n| *n == name).map(|i| i as i64)
}

/// `TerrainTopology.Enum` / `TerrainBiome.Enum` flags, as Ser writes them (`A, B`).
fn flags(key: &str, s: &str) -> Option<i64> {
    const TOPOLOGY: [&str; 31] = [
        "Field", "Cliff", "Summit", "Beachside", "Beach", "Forest", "Forestside", "Ocean", "Oceanside", "Decor", "Monument", "Road", "Roadside", "Swamp", "River", "Riverside", "Lake", "Lakeside", "Offshore", "Rail", "Railside", "Building", "Cliffside", "Mountain", "Clutter", "Alt", "Tier0", "Tier1", "Tier2", "Mainland", "Hilltop",
    ];
    const BIOME: [&str; 6] = ["Arid", "Temperate", "Tundra", "Arctic", "Jungle", "DeepSea"];
    let table: &[&str] = match key {
        "preferedTopology" | "interestTopology" => &TOPOLOGY,
        "preferedBiome" => &BIOME,
        _ => return None,
    };
    if let Ok(n) = s.parse::<i64>() {
        return Some(n);
    }
    s.split(", ").try_fold(0i64, |acc, n| Some(acc | 1 << table.iter().position(|t| *t == n)?))
}

struct Gen2 {
    clips: Map<String, Value>,
    root_motion: Map<String, Value>,
    teams: Map<String, Value>,
}

impl Gen2 {
    /// A clip or root-motion reference's keys under `k`.
    fn clip(&self, k: &str, r: &str, out: &mut Map<String, Value>) -> Result<(), String> {
        if let Some(name) = r.strip_prefix("AnimationClip:") {
            let c = self.clips.get(name).ok_or(format!("clip {name} not in gen2.json clips"))?;
            out.insert(format!("{k}.name"), name.into());
            out.insert(format!("{k}.length"), c.get("length").and_then(Value::as_f64).map_or(Value::Null, hex));
        } else if let Some(name) = r.strip_prefix("RootMotionData:") {
            let rm = self.root_motion.get(name).ok_or(format!("{name} not in gen2.json rootMotion"))?;
            out.insert(format!("{k}.name"), name.into());
            let clip = rm.get("inPlaceAnimation").filter(|c| !c.is_null());
            out.insert(format!("{k}.inPlaceAnimation.name"), clip.and_then(|c| c.get("name")).cloned().unwrap_or(Value::Null));
            out.insert(format!("{k}.inPlaceAnimation.length"), clip.and_then(|c| c.get("length")?.as_f64()).map_or(Value::Null, hex));
            for c in CURVES {
                let n = rm.get(c).and_then(|c| c.get("keys")?.as_array()).map(Vec::len);
                out.insert(format!("{k}.{c}.length"), n.map_or(Value::Null, Value::from));
            }
        }
        Ok(())
    }

    /// One serialized value at `k` (`leaf` = its own field name), flattened into `out`.
    fn put(&self, k: &str, leaf: &str, v: &Value, out: &mut Map<String, Value>) -> Result<(), String> {
        match v {
            Value::Number(n) if n.is_i64() => _ = out.insert(k.into(), v.clone()),
            Value::Number(n) => _ = out.insert(k.into(), hex(n.as_f64().unwrap_or_default())),
            Value::Bool(_) | Value::Null => _ = out.insert(k.into(), v.clone()),
            Value::String(s) if s.starts_with("AnimationClip:") || s.starts_with("RootMotionData:") => self.clip(k, s, out)?,
            Value::String(s) => {
                let n = enum_index(leaf, s).or_else(|| flags(leaf, s));
                out.insert(k.into(), n.map_or_else(|| v.clone(), Value::from));
            }
            Value::Object(o) if o.keys().all(|c| ["x", "y", "z"].contains(&c.as_str())) => {
                let a: Vec<Value> = ["x", "y", "z"].iter().filter_map(|c| o.get(*c)?.as_f64().map(hex)).collect();
                out.insert(k.into(), Value::Array(a));
            }
            Value::Object(o) => {
                for (c, x) in o {
                    // ResettableFloat's backing field (Ser lowercases it)
                    let c = if c == "defaultValue" { "DefaultValue" } else { c };
                    self.put(&format!("{k}.{c}"), c, x, out)?;
                }
            }
            Value::Array(a) if !a.is_empty() && a.iter().all(|x| x.as_str().is_some_and(|s| s.starts_with("AnimationClip:"))) => {
                let mut one = Map::new();
                for (i, x) in a.iter().enumerate() {
                    self.clip(&i.to_string(), x.as_str().unwrap_or_default(), &mut one)?;
                }
                for f in ["name", "length"] {
                    let list = (0..a.len()).map(|i| one.get(&format!("{i}.{f}")).cloned().unwrap_or(Value::Null)).collect();
                    out.insert(format!("{k}.*.{f}"), Value::Array(list));
                }
            }
            Value::Array(a) => _ = out.insert(format!("{k}.*"), Value::Array(a.clone())),
        }
        Ok(())
    }

    fn team(&self, name: &str, out: &mut Map<String, Value>) -> Result<(), String> {
        let t = self.teams.get(name).ok_or(format!("team {name} not in gen2.json teams"))?;
        let stance = |k: &str| match t.get(k).and_then(Value::as_str) {
            Some("Ignore") => Ok(0),
            Some("Attack") => Ok(1),
            Some("Fear") => Ok(2),
            s => Err(format!("NPCStance {s:?}")),
        };
        let names = |k: &str| -> Value { t.get(k).and_then(Value::as_array).into_iter().flatten().filter_map(|r| Some(Value::from(r.as_str()?.strip_prefix("NPCTeam:")?))).collect() };
        out.insert("Senses.team.name".into(), name.into());
        out.insert("Senses.team.players".into(), stance("players")?.into());
        out.insert("Senses.team.attackers".into(), stance("attackers")?.into());
        out.insert("Senses.team.attacks.*.name".into(), names("attacks"));
        out.insert("Senses.team.fears.*.name".into(), names("fears"));
        Ok(())
    }
}

fn record(class: &str, f: &str, ty: &str, v: Map<String, Value>) -> String {
    let empty = json!({"nodes": [], "s": {}});
    json!({"class": class, "depth": 0, "fn": f, "local": 1, "post": empty, "pre": {"nodes": [{"type": ty, "v": v}], "s": {}}, "seq": 0, "src": SRC}).to_string()
}

/// The class's InitShared (FSM node: state fields, team), senses-tick (serialized sense fields;
/// no statics, so `life::vision::params` takes the decompile's defaults) and agent-tick records.
fn records(g: &Gen2, p: &Value, class: &str) -> Result<[String; 3], String> {
    let fsm_type = p.get("fsmType").and_then(Value::as_str).ok_or(format!("{class}: no fsmType"))?;
    let mut fsm = Map::new();
    for (field, state) in p.get("fsm").and_then(Value::as_object).ok_or(format!("{class}: no fsm"))? {
        let Some(state) = state.as_object() else { continue };
        for (k, v) in state.iter().filter(|(k, _)| !["transitions", "endTransitions"].contains(&k.as_str())) {
            g.put(&format!("{field}.{k}"), k, v, &mut fsm)?;
        }
    }
    let senses = p.get("senses").and_then(Value::as_object).ok_or(format!("{class}: no senses"))?;
    if let Some(t) = senses.get("team").and_then(Value::as_str).and_then(|t| t.strip_prefix("NPCTeam:")) {
        g.team(t, &mut fsm)?;
    }
    for (k, v) in p.get("rootMotionPlayer").and_then(Value::as_object).into_iter().flatten() {
        g.put(&format!("AnimPlayer.{k}"), k, v, &mut fsm)?;
    }
    if let Some(d) = senses.get("timeToForgetSightings").and_then(|t| t.get("defaultValue")).and_then(Value::as_f64) {
        fsm.insert("Senses.timeToForgetSightings.Value".into(), hex(d));
    }
    let mut sense = Map::new();
    for (k, v) in senses.iter().filter(|(k, _)| *k != "team") {
        // a probe records the ResettableFloat's current value
        let k = if k == "timeToForgetSightings" { "timeToForgetSightings.Value" } else { k };
        let v = v.get("defaultValue").unwrap_or(v);
        g.put(k, k, v, &mut sense)?;
    }
    let mut agent = Map::new();
    for (k, v) in p.get("agent").and_then(Value::as_object).ok_or(format!("{class}: no agent"))? {
        g.put(k, k, v, &mut agent)?;
    }
    let init = format!("Rust.Ai.Gen2.{fsm_type}.InitShared");
    Ok([
        record(class, &init, fsm_type, fsm),
        record(class, "Rust.Ai.Gen2.SenseComponent.Tick", "SenseComponent", sense),
        record(class, "Rust.Ai.Gen2.RustNavMeshAgent.Tick", "RustNavMeshAgent", agent),
    ])
}

/// `--teams`: one team line per gen2.json prefab with a team (rsf-ai `prefab::TEAM`) and one corpse
/// line per `headDispensers` entry (`prefab::CORPSE_SOURCE`), replacing the old ones; other lines
/// stay byte-identical.
fn write_teams(j: &Value, old: &str, dst: &str) -> Result<(), String> {
    let owned = |l: &str| serde_json::from_str::<Value>(l).ok().is_some_and(|r| matches!(r.get("fn").and_then(Value::as_str), Some(rsf_ai::prefab::TEAM | rsf_ai::prefab::CORPSE_SOURCE)));
    let mut out: Vec<String> = old.lines().filter(|l| !owned(l)).map(str::to_owned).collect();
    let mut n = 0;
    for p in j.get("prefabs").and_then(Value::as_array).into_iter().flatten() {
        let Some(team) = p.get("senses").and_then(|s| s.get("team")?.as_str()?.strip_prefix("NPCTeam:")) else { continue };
        let id = p.get("prefabID").and_then(Value::as_u64).ok_or("prefab without prefabID")?;
        out.push(json!({"class": p.get("type"), "fn": rsf_ai::prefab::TEAM, "path": p.get("path"), "prefabID": id, "src": SRC, "team": team}).to_string());
        n += 1;
    }
    let mut c = 0;
    for h in j.get("headDispensers").and_then(Value::as_array).into_iter().flatten() {
        let id = h.get("prefabID").and_then(Value::as_u64).ok_or("headDispenser without prefabID")?;
        out.push(json!({"fn": rsf_ai::prefab::CORPSE_SOURCE, "path": h.get("path"), "prefabID": id, "source": h.get("source"), "sourceTeam": h.get("sourceTeam"), "src": SRC}).to_string());
        c += 1;
    }
    eprintln!("{n} team lines, {c} corpse lines");
    std::fs::write(dst, out.join("\n") + "\n").map_err(|e| format!("{dst}: {e}"))
}

fn main() -> Result<(), String> {
    let a: Vec<String> = std::env::args().collect();
    let (Some(src), Some(dst)) = (a.get(1), a.get(2)) else {
        return Err("usage: ai-gen2-init <gen2.json> <prefabs.jsonl> <Class>... | --teams".into());
    };
    let j: Value = serde_json::from_str(&std::fs::read_to_string(src).map_err(|e| format!("{src}: {e}"))?).map_err(|e| format!("{src}: {e}"))?;
    let table = |k: &str| j.get(k).and_then(Value::as_object).cloned().ok_or(format!("{src}: no {k}"));
    let g = Gen2 { clips: table("clips")?, root_motion: table("rootMotion")?, teams: table("teams")? };
    let old = std::fs::read_to_string(dst).map_err(|e| format!("{dst}: {e}"))?;
    if a.get(3).map(String::as_str) == Some("--teams") {
        return write_teams(&j, &old, dst);
    }
    let classes = &a[3..];
    // `--teams` owns the team lines
    let ours = |l: &str| {
        serde_json::from_str::<Value>(l).ok().is_some_and(|r| {
            r.get("src").and_then(Value::as_str) == Some(SRC)
                && r.get("fn").and_then(Value::as_str) != Some(rsf_ai::prefab::TEAM)
                && r.get("class").and_then(Value::as_str).is_some_and(|c| classes.iter().any(|x| x == c))
        })
    };
    // the new records take the old ones' place (the first one's line), else go last
    let at = old.lines().position(ours);
    let mut out: Vec<String> = old.lines().filter(|l| !ours(l)).map(str::to_owned).collect();
    let mut new = Vec::new();
    for class in classes {
        let p = j.get("prefabs").and_then(Value::as_array).into_iter().flatten().find(|p| p.get("type").and_then(Value::as_str) == Some(class));
        new.extend(records(&g, p.ok_or(format!("{class}: not in gen2.json prefabs"))?, class)?);
        eprintln!("{class}: InitShared + senses + agent records");
    }
    let at = at.unwrap_or(out.len());
    out.splice(at..at, new);
    std::fs::write(dst, out.join("\n") + "\n").map_err(|e| format!("{dst}: {e}"))
}

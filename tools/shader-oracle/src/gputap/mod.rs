//! `gputap <raw dir>[,<raw dir>...] [--build B] [--out <state.json | dir>]`: decodes captures of
//! tools/il2cpp/gputap (frame.json + shaders/ + cb/, README.md § Raw capture) into
//! docs/client/STATE-DUMP.md's state.json: one `draws` entry per bound stage with the
//! identified shader, pass, keywords and named constants, plus the frame's `globals` and
//! `compute` values. Default output: `<raw>/../../vanilla-gpu/<scene>.json`.

mod cache;
mod decode;
mod index;

use crate::assets::Res;
use decode::Accum;
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

#[derive(Deserialize)]
struct Frame {
    build: String,
    scene: String,
    #[serde(default)]
    t_ms: u64,
    #[serde(default)]
    stats: Value,
    draws: Vec<RawDraw>,
}

#[derive(Deserialize)]
struct RawDraw {
    seq: u64,
    call: String,
    kind: String,
    #[serde(default)]
    args: Vec<u64>,
    stages: BTreeMap<String, RawStage>,
    #[serde(default)]
    targets: Option<Value>,
    #[serde(default)]
    depth_target: Option<Value>,
    #[serde(default)]
    state: Option<Value>,
}

#[derive(Deserialize)]
struct RawStage {
    shader: Option<String>,
    #[serde(default)]
    cbuffers: Vec<RawCb>,
    #[serde(default)]
    srvs: Vec<RawSrv>,
}

#[derive(Deserialize)]
struct RawCb {
    slot: u32,
    blob: Option<String>,
}

#[derive(Deserialize)]
struct RawSrv {
    slot: u32,
    texture: Option<Value>,
}

const STAGE_ORDER: [&str; 6] = ["vs", "hs", "ds", "gs", "ps", "cs"];

struct Capture {
    dir: PathBuf,
    frame: Frame,
}

fn read(path: &Path) -> Res<Vec<u8>> {
    Ok(std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?)
}

fn load(dir: &Path) -> Res<Capture> {
    let text = String::from_utf8(read(&dir.join("frame.json"))?)?;
    let frame = serde_json::from_str(&text).map_err(|e| format!("{}/frame.json: {e}", dir.display()))?;
    Ok(Capture { dir: dir.to_path_buf(), frame })
}

/// Every shader the captures reference: bytecode, and its index by shader key.
struct Programs {
    codes: Vec<Vec<u8>>,
    at: HashMap<String, usize>,
}

fn shader_codes(caps: &[Capture]) -> Res<Programs> {
    let (mut codes, mut at) = (Vec::new(), HashMap::new());
    for c in caps {
        for d in &c.frame.draws {
            for key in d.stages.values().filter_map(|s| s.shader.as_ref()) {
                if !at.contains_key(key) {
                    at.insert(key.clone(), codes.len());
                    codes.push(read(&c.dir.join("shaders").join(format!("{key}.dxbc")))?);
                }
            }
        }
    }
    Ok(Programs { codes, at })
}

struct Decoded {
    draws: Vec<Value>,
    globals: Accum,
    compute: BTreeMap<String, Accum>,
    identified: usize,
    unidentified: usize,
}

fn stage_entry(cap: &Capture, d: &RawDraw, stage: &str, s: &RawStage, id: Option<&index::Ident>, code: Option<&[u8]>, out: &mut Decoded) -> Res<Value> {
    let mut e = json!({ "seq": d.seq, "kind": d.kind, "stage": stage, "shader": id.map(|i| i.shader.clone()) });
    if let Some(c) = code {
        e["dxbc_hash"] = json!(decode::fnv64(c));
    }
    let Some(id) = id else {
        if s.shader.is_none() {
            e["unknown"] = json!("shader created before attach");
        }
        out.unidentified += 1;
        return Ok(e);
    };
    out.identified += 1;
    e["pass"] = json!(id.pass);
    e["keywords"] = json!(id.keywords);
    let mut bound = Vec::new();
    for cb in &s.cbuffers {
        if let Some(b) = &cb.blob {
            bound.push((cb.slot, read(&cap.dir.join("cb").join(b))?));
        }
    }
    let mut named = Map::new();
    for (cbname, name, ty, v) in decode::cbuffer_values(&id.cbuffers, &bound) {
        if id.compute {
            out.compute.entry(id.shader.clone()).or_default().add(&name, ty, &v);
        } else if decode::is_global(&cbname, &name, &id.props) {
            out.globals.add(&name, ty, &v);
        }
        named.insert(name, v);
    }
    e["cbuffers"] = Value::Object(named);
    let mut srvs = Map::new();
    for t in &s.srvs {
        let Some(name) = id.textures.iter().find(|(r, _)| *r == t.slot).map(|(_, n)| n.clone()) else {
            continue;
        };
        let tex = t.texture.clone().unwrap_or(Value::Null);
        if !id.compute && !id.props.contains(&name) {
            out.globals.add(&name, "texture", &tex);
        }
        srvs.insert(name, tex);
    }
    if !srvs.is_empty() {
        e["srvs"] = Value::Object(srvs);
    }
    Ok(e)
}

fn decode_capture(cap: &Capture, ids: &[Option<index::Ident>], p: &Programs) -> Res<Decoded> {
    let (codes, at) = (&p.codes, &p.at);
    let mut out = Decoded { draws: Vec::new(), globals: Accum::default(), compute: BTreeMap::new(), identified: 0, unidentified: 0 };
    for d in &cap.frame.draws {
        let mut first = true;
        for stage in STAGE_ORDER {
            let Some(s) = d.stages.get(stage) else { continue };
            let i = s.shader.as_ref().and_then(|k| at.get(k)).copied();
            let mut e = stage_entry(cap, d, stage, s, i.and_then(|i| ids[i].as_ref()), i.map(|i| codes[i].as_slice()), &mut out)?;
            // Draw-level fields sit on the draw's first stage entry.
            if first {
                e["call"] = json!(d.call);
                e["args"] = json!(d.args);
                for (k, v) in [("targets", &d.targets), ("depth_target", &d.depth_target), ("state", &d.state)] {
                    if let Some(v) = v {
                        e[k] = v.clone();
                    }
                }
                first = false;
            }
            out.draws.push(e);
        }
    }
    Ok(out)
}

fn default_out(dir: &Path, scene: &str) -> PathBuf {
    let label = dir.parent().and_then(Path::parent).unwrap_or(Path::new("."));
    label.join("vanilla-gpu").join(format!("{scene}.json"))
}

pub fn cli(dirs: &[PathBuf], build: Option<&str>, out: Option<&Path>) -> Res<bool> {
    let caps = dirs.iter().map(|d| load(d)).collect::<Res<Vec<_>>>()?;
    let programs = shader_codes(&caps)?;
    println!("gputap: {} captures, {} distinct programs; identifying", caps.len(), programs.codes.len());
    let ids = cache::identify(&programs.codes, caps.first().and_then(|c| cache::path_for(&c.dir)).as_deref())?;
    let mut any = false;
    for cap in &caps {
        let d = decode_capture(cap, &ids, &programs)?;
        let f = &cap.frame;
        let compute: Map<String, Value> = d.compute.iter().map(|(k, a)| (k.clone(), Value::Object(a.json()))).collect();
        let state = json!({
            "schema": 1,
            "source": "vanilla-gpu",
            "build": build.unwrap_or(&f.build),
            "scene": f.scene,
            "t_ms": f.t_ms,
            "globals": d.globals.json(),
            "compute": compute,
            "draws": d.draws,
            "gputap": { "stats": f.stats, "stage_entries_identified": d.identified, "stage_entries_unidentified": d.unidentified },
        });
        let path = match out {
            Some(o) if caps.len() == 1 && o.extension().is_some_and(|e| e == "json") => o.to_path_buf(),
            Some(o) => o.join(format!("{}.json", f.scene)),
            None => default_out(&cap.dir, &f.scene),
        };
        if let Some(p) = path.parent() {
            std::fs::create_dir_all(p)?;
        }
        std::fs::write(&path, serde_json::to_string_pretty(&state)?)?;
        println!("gputap: {}: {} stage entries ({} identified, {} not), {} globals -> {}",
            f.scene, d.draws.len(), d.identified, d.unidentified, state["globals"].as_object().map_or(0, Map::len), path.display());
        any |= d.identified > 0;
    }
    Ok(any)
}

//! `--animators <prefab> --animators-out <file>`: every Animator under a prefab as JSON: its path below the root, its
//! fields, its AnimatorController's and that one's AnimationClips' in `m_AnimationClips` order (a state's `m_ClipID`).

use std::error::Error;
use std::path::Path;

use rsf_assets::serialized::CLASS_TRANSFORM;
use rsf_assets::typed::{GameObject, Transform};
use rsf_assets::{Library, Located, Resolver, Value, behaviour, catalog};
use serde_json::{Value as Json, json};

const CLASS_ANIMATOR: i32 = 95;

pub fn run(dir: &Path, prefab: &str, out: &str) -> Result<(), Box<dyn Error>> {
    let lib = Library::open_dir(dir)?;
    let res = Resolver::new(&lib);
    let cat = catalog::build(&res);
    let root = cat.find(prefab).ok_or_else(|| format!("no prefab {prefab}"))?;
    let mut found = Vec::new();
    let mut stack = vec![(root, String::new())];
    while let Some((at, path)) = stack.pop() {
        let go: GameObject = res.typed(at)?;
        for c in &go.components {
            let Some(comp) = res.resolve(at.section, *c)? else { continue };
            match comp.object.class_id {
                CLASS_TRANSFORM => {
                    let t: Transform = res.typed(comp)?;
                    for k in &t.children {
                        let Some(kt) = res.resolve(at.section, *k)? else { continue };
                        let kt: Transform = res.typed(kt)?;
                        let Some(g) = res.resolve(at.section, kt.game_object)? else { continue };
                        let name = res.typed::<GameObject>(g)?.name.to_string();
                        stack.push((g, if path.is_empty() { name } else { format!("{path}/{name}") }));
                    }
                }
                CLASS_ANIMATOR => found.push(animator(&res, comp, &path)?),
                _ => {}
            }
        }
    }
    std::fs::write(out, serde_json::to_vec(&found)?)?;
    println!("{} animators to {out}", found.len());
    Ok(())
}

fn animator(res: &Resolver<'_>, at: Located<'_>, path: &str) -> Result<Json, Box<dyn Error>> {
    let fields = behaviour::fields(res, at)?;
    let mut clips = Vec::new();
    let mut controller = Json::Null;
    let target = fields.get("m_Controller").and_then(Value::as_asset_ref);
    if let Some(c) = target.map(|r| res.resolve(at.section, r)).transpose()?.flatten() {
        let v = behaviour::fields(res, c)?;
        for r in v.get("m_AnimationClips").and_then(Value::as_array).unwrap_or(&[]).iter().filter_map(Value::as_asset_ref) {
            // a missing clip keeps its index
            clips.push(res.resolve(c.section, r)?.map(|l| behaviour::fields(res, l).map(|v| to_json(&v))).transpose()?.unwrap_or(Json::Null));
        }
        controller = to_json(&v);
    }
    Ok(json!({ "path": path, "animator": to_json(&fields), "controller": controller, "clips": clips }))
}

fn to_json(v: &Value) -> Json {
    match v {
        Value::Int(i) => json!(i),
        Value::Float(f) => json!(f),
        Value::Bool(b) => json!(b),
        Value::Str(s) => json!(s),
        Value::Bytes(b) => json!(b),
        Value::Array(a) => Json::Array(a.iter().map(to_json).collect()),
        Value::Map(m) => Json::Object(m.iter().map(|(k, v)| (k.clone(), to_json(v))).collect()),
        Value::Pptr(file, path) => json!({ "file": file, "path": path }),
    }
}

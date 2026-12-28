//! `--prefab <path> [--fields <n>]`: one prefab's GameObject tree (`name @pathid`: a UnityEvent
//! target `@0:<pathid>` names it) with every component; Unity
//! classes by id, MonoBehaviours by script name, each Transform's local TRS, and (up to `n` chars) each non-geometry
//! component's fields, GameObjectRef guids shown as their manifest path. For finding how Rust
//! encodes LODs and nested prefabs.

use rsf_assets::behaviour;
use rsf_assets::catalog::{self, Catalog};
use rsf_assets::serialized::{CLASS_GAMEOBJECT, CLASS_MONOBEHAVIOUR, CLASS_TRANSFORM};
use rsf_assets::typed::{GameObject, Transform};
use rsf_assets::{Library, Located, Resolver, Value};
use std::collections::BTreeMap;
use std::error::Error;
use std::fmt::Write;
use std::path::Path;

/// Classes whose fields are geometry/material plumbing, not structure (BoxColliders print: trigger
/// volumes).
const QUIET: &[i32] = &[CLASS_GAMEOBJECT, CLASS_TRANSFORM, 33, 23, 64];

pub fn run(dir: &Path, prefab: &str, max_chars: usize) -> Result<(), Box<dyn Error>> {
    let lib = Library::open_dir(dir)?;
    let res = Resolver::new(&lib);
    let cat = catalog::build(&res);
    let root = cat
        .find(prefab)
        .ok_or_else(|| format!("no prefab {prefab}"))?;
    let mut stack = vec![(root, 0usize)];
    while let Some((at, depth)) = stack.pop() {
        let go: GameObject = res.typed(at)?;
        println!(
            "{:indent$}{} @{} layer {} tag {}{}",
            "",
            go.name,
            at.object.path_id,
            go.layer,
            go.tag,
            if go.is_active { "" } else { " [inactive]" },
            indent = depth * 2
        );
        let mut kids = Vec::new();
        for c in &go.components {
            let Some(comp) = res.resolve(at.section, *c)? else {
                continue;
            };
            let line = describe(&res, &cat, comp, max_chars);
            println!("{:indent$}  - {line}", "", indent = depth * 2);
            if comp.object.class_id == CLASS_TRANSFORM {
                let t: Transform = res.typed(comp)?;
                println!(
                    "{:indent$}    local pos {:?} rot {:?} scale {:?}",
                    "",
                    t.local_position,
                    t.local_rotation,
                    t.local_scale,
                    indent = depth * 2
                );
                for k in &t.children {
                    let Some(kt) = res.resolve(at.section, *k)? else {
                        continue;
                    };
                    if kt.object.class_id != CLASS_TRANSFORM {
                        println!("{:indent$}  UI child, class {}: not followed", "", kt.object.class_id, indent = depth * 2);
                        continue;
                    }
                    let kt: Transform = res.typed(kt)?;
                    if let Some(g) = res.resolve(at.section, kt.game_object)? {
                        kids.push((g, depth + 1));
                    }
                }
            }
        }
        stack.extend(kids.into_iter().rev());
    }
    Ok(())
}

fn describe(res: &Resolver<'_>, cat: &Catalog<'_>, comp: Located<'_>, max_chars: usize) -> String {
    let class = comp.object.class_id;
    let mut out = format!("class {class} #{}", comp.object.path_id);
    if class == CLASS_MONOBEHAVIOUR {
        match behaviour::behaviour(res, comp) {
            Ok(Some(b)) => {
                let _ = write!(
                    out,
                    " {}{}",
                    b.script,
                    if b.enabled { "" } else { " (off)" }
                );
            }
            Ok(None) => out.push_str(" <unresolved script>"),
            Err(e) => {
                let _ = write!(out, " <{e}>");
            }
        }
    }
    if max_chars > 0 && !QUIET.contains(&class) {
        let text = match behaviour::fields(res, comp) {
            Ok(v) => compact(&v, cat),
            Err(e) => format!("<{e}>"),
        };
        let cut: String = text.chars().take(max_chars).collect();
        let _ = write!(out, "  {cut}");
    }
    out
}

/// `--behaviour <script>`: every MonoBehaviour (prefab component or ScriptableObject) whose script
/// name contains `script` (case-insensitive), with its section and all fields.
pub fn behaviours(dir: &Path, script: &str, max_chars: usize) -> Result<(), Box<dyn Error>> {
    let lib = Library::open_dir(dir)?;
    let res = Resolver::new(&lib);
    let cat = catalog::build(&res);
    let ids: Vec<_> = res.ids().collect();
    for id in ids {
        let Ok(s) = res.section(id) else { continue };
        for o in
            s.sf.objects
                .iter()
                .filter(|o| o.class_id == CLASS_MONOBEHAVIOUR)
        {
            let at = Located {
                section: id,
                object: o,
            };
            let Ok(Some(b)) = behaviour::behaviour(&res, at) else {
                continue;
            };
            if !b.script.to_ascii_lowercase().contains(script) {
                continue;
            }
            let name = match behaviour::fields(&res, at) {
                Ok(Value::Map(m)) => m.get("m_Name").and_then(Value::as_str).map(str::to_owned),
                _ => None,
            };
            println!(
                "{} {:?} in {}: {}",
                b.script,
                name.unwrap_or_default(),
                res.name(id),
                describe(&res, &cat, at, max_chars)
            );
        }
    }
    Ok(())
}

/// `--prefab-refs`: over every prefab scene's MonoBehaviours, which (script, field path) hold
/// GameObjectRef guids that name catalog prefabs, with counts and an example.
pub fn refs(dir: &Path) -> Result<(), Box<dyn Error>> {
    let lib = Library::open_dir(dir)?;
    let res = Resolver::new(&lib);
    let cat = catalog::build(&res);
    let mut seen: BTreeMap<(String, String), (usize, String)> = BTreeMap::new();
    let scenes: Vec<_> = res
        .ids()
        .filter(|&id| {
            let n = res.name(id);
            n.contains("AssetScene") && !n.ends_with(".sharedAssets")
        })
        .collect();
    for id in scenes {
        let s = res.section(id)?;
        for o in
            s.sf.objects
                .iter()
                .filter(|o| o.class_id == CLASS_MONOBEHAVIOUR)
        {
            let at = Located {
                section: id,
                object: o,
            };
            let Ok(Some(b)) = behaviour::behaviour(&res, at) else {
                continue;
            };
            let Ok(v) = behaviour::fields(&res, at) else {
                continue;
            };
            let mut found = Vec::new();
            guid_refs(&v, String::new(), &cat, &mut found);
            for (field, path) in found {
                let e = seen.entry((b.script.clone(), field)).or_insert((0, path));
                e.0 += 1;
            }
        }
    }
    for ((script, field), (n, example)) in &seen {
        println!("{n:7} {script}.{field}  e.g. {example}");
    }
    Ok(())
}

fn guid_refs(v: &Value<'_>, path: String, cat: &Catalog<'_>, out: &mut Vec<(String, String)>) {
    match v {
        Value::Map(m) => {
            if let Some(g) = m.get("guid").and_then(Value::as_str)
                && let Some(p) = cat.guid_path(g)
            {
                out.push((path.clone(), p));
            }
            for (k, v) in m {
                let sub = if path.is_empty() {
                    k.clone()
                } else {
                    format!("{path}.{k}")
                };
                guid_refs(v, sub, cat, out);
            }
        }
        Value::Array(a) => {
            for v in a {
                guid_refs(v, format!("{path}[]"), cat, out);
            }
        }
        _ => {}
    }
}

/// One-line rendering; arrays show their length and first elements.
fn compact(v: &Value<'_>, cat: &Catalog<'_>) -> String {
    match v {
        Value::Int(i) => i.to_string(),
        Value::Float(f) => format!("{f:.3}"),
        Value::Bool(b) => b.to_string(),
        Value::Str(s) => format!("{s:?}"),
        Value::Bytes(b) => format!("<{} bytes>", b.len()),
        Value::Pptr(f, p) => format!("@{f}:{p}"),
        Value::Array(a) => {
            let items: Vec<String> = a.iter().take(6).map(|v| compact(v, cat)).collect();
            format!("[{}; {}]", a.len(), items.join(", "))
        }
        Value::Map(m) if m.len() == 1 && m.contains_key("guid") => {
            let guid = m.get("guid").and_then(Value::as_str).unwrap_or("");
            match cat.manifest.path_of(guid) {
                Some(p) => format!("<{p}>"),
                None => format!("<guid {guid:?}>"),
            }
        }
        Value::Map(m) => {
            let items: Vec<String> = m
                .iter()
                .filter(|(k, _)| !matches!(k.as_str(), "m_GameObject" | "m_Script" | "m_Name"))
                .map(|(k, v)| format!("{k}={}", compact(v, cat)))
                .collect();
            format!("{{{}}}", items.join(" "))
        }
    }
}

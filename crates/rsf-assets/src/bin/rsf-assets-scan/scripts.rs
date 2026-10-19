//! `--scripts <A,B,..>`: every MonoBehaviour (prefab components and ScriptableObject assets)
//! running one of the named scripts, with its container path when it has one and every field
//! in full; PPtrs print the target's class and `m_Name`. For reading Rust's data assets
//! (FoliagePlacement, FoliageGrid, DecorSpawn, ...).

use rsf_assets::object::AssetRef;
use rsf_assets::serialized::{CLASS_ASSETBUNDLE, CLASS_MONOBEHAVIOUR};
use rsf_assets::{Library, Located, Resolver, SectionId, Value, assetbundle, behaviour};
use std::collections::HashMap;
use std::error::Error;
use std::fmt::Write;
use std::path::Path;

pub fn run(dir: &Path, scripts: &[&str]) -> Result<(), Box<dyn Error>> {
    let lib = Library::open_dir(dir)?;
    let res = Resolver::new(&lib);
    let ids: Vec<SectionId> = res.ids().collect();
    let mut containers: HashMap<(SectionId, i64), String> = HashMap::new();
    for &id in &ids {
        let Ok(s) = res.section(id) else { continue };
        for o in s.sf.objects.iter().filter(|o| o.class_id == CLASS_ASSETBUNDLE) {
            for e in assetbundle::read(&s.data, o).unwrap_or_default() {
                containers.insert((id, e.path_id), e.path);
            }
        }
    }
    let mut script_of: HashMap<(SectionId, AssetRef), Option<String>> = HashMap::new();
    for &id in &ids {
        let Ok(s) = res.section(id) else { continue };
        for o in s.sf.objects.iter().filter(|o| o.class_id == CLASS_MONOBEHAVIOUR) {
            let at = Located {
                section: id,
                object: o,
            };
            let Ok((_, script)) = behaviour::header(s, o) else {
                continue;
            };
            let name = script_of.entry((id, script)).or_insert_with(|| {
                let target = res.resolve(id, script).ok().flatten()?;
                behaviour::script_name(&res, target).ok()
            });
            let Some(name) = name.as_deref() else { continue };
            if !scripts.contains(&name) {
                continue;
            }
            let v = match behaviour::fields(&res, at) {
                Ok(v) => v,
                Err(e) => {
                    println!("== {name} {}#{}: <{e}>", res.name(id), o.path_id);
                    continue;
                }
            };
            let path = containers
                .get(&(id, o.path_id))
                .map_or(String::new(), |p| format!(" {p}"));
            println!("== {name} {}#{}{path}", res.name(id), o.path_id);
            let mut out = String::new();
            pretty(&res, id, &v, 1, &mut out);
            print!("{out}");
        }
    }
    Ok(())
}

/// `m_Name` of a named object: its first field, read without building the object (a
/// MonoBehaviour's through the generic reader: it follows the script header).
fn object_name(res: &Resolver<'_>, at: Located<'_>) -> Option<String> {
    if at.object.class_id == CLASS_MONOBEHAVIOUR {
        let v = behaviour::fields(res, at).ok()?;
        return v.get("m_Name").and_then(Value::as_str).map(str::to_owned);
    }
    let s = res.section(at.section).ok()?;
    let first = s.sf.nodes(at.object).iter().find(|n| n.level == 1)?;
    if first.name != "m_Name" {
        return None;
    }
    let b = s.data.get(at.object.start..)?;
    let len = u32::from_le_bytes(b.get(..4)?.try_into().ok()?) as usize;
    Some(String::from_utf8_lossy(b.get(4..4 + len)?).into_owned())
}

fn pptr(res: &Resolver<'_>, from: SectionId, file_id: i32, path_id: i64) -> String {
    if path_id == 0 {
        return "null".into();
    }
    let r = AssetRef { file_id, path_id };
    match res.resolve(from, r) {
        Ok(Some(at)) => format!(
            "@class {} {:?} ({}#{path_id})",
            at.object.class_id,
            object_name(res, at).unwrap_or_default(),
            res.name(at.section)
        ),
        _ => format!("@{file_id}:{path_id} (unresolved)"),
    }
}

fn pretty(res: &Resolver<'_>, from: SectionId, v: &Value<'_>, depth: usize, out: &mut String) {
    let pad = "  ".repeat(depth);
    let Value::Map(m) = v else { return };
    for (k, v) in m {
        if matches!(k.as_str(), "m_GameObject" | "m_Script") {
            continue;
        }
        match v {
            Value::Map(_) => {
                let _ = writeln!(out, "{pad}{k}:");
                pretty(res, from, v, depth + 1, out);
            }
            Value::Array(a) if a.iter().any(|x| matches!(x, Value::Map(_))) => {
                let _ = writeln!(out, "{pad}{k}: [{}]", a.len());
                for (i, x) in a.iter().enumerate() {
                    let _ = writeln!(out, "{pad}  [{i}]");
                    pretty(res, from, x, depth + 2, out);
                }
            }
            _ => {
                let _ = writeln!(out, "{pad}{k} = {}", scalar(res, from, v));
            }
        }
    }
}

fn scalar(res: &Resolver<'_>, from: SectionId, v: &Value<'_>) -> String {
    match v {
        Value::Int(i) => i.to_string(),
        Value::Float(f) => format!("{f}"),
        Value::Bool(b) => b.to_string(),
        Value::Str(s) => format!("{s:?}"),
        Value::Bytes(b) => format!("<{} bytes>", b.len()),
        Value::Pptr(f, p) => pptr(res, from, *f, *p),
        Value::Array(a) => {
            let items: Vec<String> = a.iter().take(64).map(|x| scalar(res, from, x)).collect();
            format!("[{}; {}]", a.len(), items.join(", "))
        }
        Value::Map(_) => "{..}".into(),
    }
}

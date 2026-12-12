//! MonoBehaviours: which script a component runs (through its `m_Script` MonoScript) and its
//! serialized fields through the generic reader. Rust's own components (LOD, prefab refs) are
//! read this way; their field layout comes from each object's type tree.

use crate::catalog::Catalog;
use crate::object::{AssetRef, Value};
use crate::reader::bad;
use crate::resolve::{Located, Resolver, SectionId};
use crate::section::Section;
use crate::serialized::{CLASS_MONOBEHAVIOUR, CLASS_MONOSCRIPT, Object};
use crate::typed::GameObject;
use crate::typetree::TypeInfo;
use std::collections::HashMap;
use std::io;

/// `m_GameObject` (PPtr, 12 bytes) and `m_Enabled` (bool, aligned to 4) precede `m_Script`.
const SCRIPT_OFFSET: usize = 16;

/// A MonoBehaviour's `m_Enabled` and `m_Script`, read from fixed offsets after checking the
/// type tree's leading fields (the generic reader would build every script field).
pub fn header(section: &Section<'_>, o: &Object) -> io::Result<(bool, AssetRef)> {
    if o.class_id != CLASS_MONOBEHAVIOUR {
        return Err(bad(format!("class {} is not a MonoBehaviour", o.class_id)));
    }
    let names: Vec<&str> = section
        .sf
        .nodes(o)
        .iter()
        .filter(|n| n.level == 1)
        .take(3)
        .map(|n| n.name.as_str())
        .collect();
    if !names.is_empty() && names != ["m_GameObject", "m_Enabled", "m_Script"] {
        return Err(bad(format!("unexpected MonoBehaviour header {names:?}")));
    }
    let b = section
        .data
        .get(o.start..o.start + SCRIPT_OFFSET + 12)
        .ok_or_else(|| bad("MonoBehaviour shorter than its header"))?;
    let le_i32 = |at: usize| i32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]);
    let mut path = [0u8; 8];
    path.copy_from_slice(&b[SCRIPT_OFFSET + 4..SCRIPT_OFFSET + 12]);
    Ok((
        b[12] != 0,
        AssetRef {
            file_id: le_i32(SCRIPT_OFFSET),
            path_id: i64::from_le_bytes(path),
        },
    ))
}

/// `Namespace.Class` (or `Class`) of a MonoScript.
pub fn script_name<B: AsRef<[u8]>>(res: &Resolver<'_, B>, at: Located<'_>) -> io::Result<String> {
    if at.object.class_id != CLASS_MONOSCRIPT {
        return Err(bad(format!(
            "class {} is not a MonoScript",
            at.object.class_id
        )));
    }
    let v = res.section(at.section)?.read(at.object)?;
    let class = v.get("m_ClassName").and_then(Value::as_str).unwrap_or("");
    Ok(match v.get("m_Namespace").and_then(Value::as_str) {
        Some(ns) if !ns.is_empty() => format!("{ns}.{class}"),
        _ => class.to_string(),
    })
}

/// Every MonoBehaviour type of one section that carries a tree, with its script's name: the
/// script's serialized layout without reading an object. Types whose script doesn't resolve
/// are left out.
pub fn script_types<'r, B: AsRef<[u8]>>(
    res: &'r Resolver<'_, B>,
    id: SectionId,
) -> io::Result<Vec<(String, &'r TypeInfo)>> {
    let sf = &res.section(id)?.sf;
    let mut out = Vec::new();
    for t in &sf.types {
        if t.class_id != CLASS_MONOBEHAVIOUR || t.nodes.is_empty() {
            continue;
        }
        let Some(&(file_id, path_id)) = usize::try_from(t.script_type_index)
            .ok()
            .and_then(|i| sf.script_refs.get(i))
        else {
            continue;
        };
        if let Some(at) = res.resolve(id, AssetRef { file_id, path_id })? {
            out.push((script_name(res, at)?, t));
        }
    }
    Ok(out)
}

/// Every MonoBehaviour in the library running `script` (`Namespace.Class`), found through each
/// section's type table: no object is read. Sections that fail to parse are skipped.
pub fn of_script<'r, B: AsRef<[u8]>>(res: &'r Resolver<'_, B>, script: &str) -> Vec<Located<'r>> {
    let mut out = Vec::new();
    for id in res.ids() {
        let Ok(s) = res.section(id) else { continue };
        let runs = |t: &TypeInfo| {
            let r = usize::try_from(t.script_type_index).ok();
            let Some(&(file_id, path_id)) = r.and_then(|i| s.sf.script_refs.get(i)) else {
                return false;
            };
            let at = res.resolve(id, AssetRef { file_id, path_id });
            at.ok().flatten().and_then(|at| script_name(res, at).ok()).as_deref() == Some(script)
        };
        let types: Vec<bool> = s
            .sf
            .types
            .iter()
            .map(|t| t.class_id == CLASS_MONOBEHAVIOUR && runs(t))
            .collect();
        let hits = s.sf.objects.iter().filter(|o| types.get(o.type_index) == Some(&true));
        out.extend(hits.map(|object| Located { section: id, object }));
    }
    out
}

/// A MonoBehaviour component: enabled flag, script name and the located object.
pub struct Behaviour<'r> {
    pub at: Located<'r>,
    pub enabled: bool,
    pub script: String,
}

/// Resolves a MonoBehaviour's script; `None` when the script reference doesn't resolve.
pub fn behaviour<'r, B: AsRef<[u8]>>(
    res: &'r Resolver<'_, B>,
    at: Located<'r>,
) -> io::Result<Option<Behaviour<'r>>> {
    let (enabled, script) = header(res.section(at.section)?, at.object)?;
    let Some(s) = res.resolve(at.section, script)? else {
        return Ok(None);
    };
    Ok(Some(Behaviour {
        at,
        enabled,
        script: script_name(res, s)?,
    }))
}

/// The MonoBehaviours of one section running one of `scripts` (class names, no namespace).
/// Each distinct script reference is resolved once.
pub fn in_section<'r, B: AsRef<[u8]>>(
    res: &'r Resolver<'_, B>,
    id: SectionId,
    scripts: &[&str],
) -> io::Result<Vec<Behaviour<'r>>> {
    let s = res.section(id)?;
    let mut names: HashMap<AssetRef, Option<String>> = HashMap::new();
    let mut out = Vec::new();
    for o in s.sf.objects.iter().filter(|o| o.class_id == CLASS_MONOBEHAVIOUR) {
        let Ok((enabled, script)) = header(s, o) else {
            continue;
        };
        let name = names.entry(script).or_insert_with(|| {
            let at = res.resolve(id, script).ok().flatten()?;
            script_name(res, at).ok()
        });
        if let Some(name) = name
            && scripts.contains(&name.rsplit('.').next().unwrap_or(""))
        {
            out.push(Behaviour {
                at: Located {
                    section: id,
                    object: o,
                },
                enabled,
                script: name.clone(),
            });
        }
    }
    Ok(out)
}

/// The MonoBehaviours on one GameObject itself (not its children), scripts resolved. Item and
/// held-entity prefab roots ship inactive; neither that nor `m_Enabled` filters here.
pub fn on_game_object<'r, B: AsRef<[u8]>>(
    res: &'r Resolver<'_, B>,
    go: Located<'_>,
) -> io::Result<Vec<Behaviour<'r>>> {
    let g: GameObject = res.typed(go).map_err(io::Error::other)?;
    let mut out = Vec::new();
    for c in &g.components {
        let Some(at) = res.resolve(go.section, *c)? else {
            continue;
        };
        if at.object.class_id == CLASS_MONOBEHAVIOUR
            && let Some(b) = behaviour(res, at)?
        {
            out.push(b);
        }
    }
    Ok(out)
}

/// Script names (`Namespace.Class`) on a catalog prefab's root GameObject.
pub fn root_scripts<B: AsRef<[u8]>>(
    res: &Resolver<'_, B>,
    catalog: &Catalog<'_>,
    path: &str,
) -> io::Result<Vec<String>> {
    let at = catalog
        .find(&path.to_ascii_lowercase())
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, format!("no prefab {path}")))?;
    Ok(on_game_object(res, at)?
        .into_iter()
        .map(|b| b.script)
        .collect())
}

/// Every field of a MonoBehaviour through its type tree.
pub fn fields<'r, B: AsRef<[u8]>>(
    res: &'r Resolver<'_, B>,
    at: Located<'_>,
) -> io::Result<Value<'r>> {
    res.section(at.section)?.read(at.object)
}

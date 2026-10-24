//! `--extra`: every MonoBehaviour of named non-construction prefabs (locks' `Deployable`, item
//! prefabs' `ItemBlueprint`), PPtrs to an `ItemDefinition` written as `item:<shortname>`.

use rsf_assets::{Located, SectionId, Value, behaviour};
use serde_json::{Map, Value as Json, json};

use crate::json::Cx;
use crate::walk::walk;

/// Each path in `list` (comma-separated, lowercase asset paths): `{path, behaviours: [{node,
/// pos, scale (root space), type, fields}]}`; a path not in the bundles is listed under `missing`.
pub fn run(cx: &Cx<'_, '_>, list: &str) -> Json {
    let mut prefabs = Vec::new();
    let mut missing = Vec::new();
    for path in list.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let path = path.to_ascii_lowercase();
        let Some(root) = cx.cat.find(&path) else {
            missing.push(path);
            continue;
        };
        let Ok(nodes) = walk(cx.res, root) else {
            missing.push(path);
            continue;
        };
        let mut out = Vec::new();
        for (i, n) in nodes.iter().enumerate() {
            for (ty, at) in &n.behaviours {
                out.push(json!({ "node": i, "pos": n.pose.pos, "scale": n.pose.scale,
                                 "type": ty, "fields": fields(cx, *at) }));
            }
        }
        prefabs.push(json!({ "path": path, "behaviours": out }));
    }
    json!({ "prefabs": prefabs, "missing": missing })
}

fn fields(cx: &Cx<'_, '_>, at: Located<'_>) -> Json {
    match behaviour::fields(cx.res, at) {
        Ok(v) => {
            let mut j = value(cx, at.section, &v);
            if let Some(m) = j.as_object_mut() {
                for k in ["m_GameObject", "m_Script", "m_Name", "m_EditorHideFlags"] {
                    m.remove(k);
                }
            }
            j
        }
        Err(e) => json!({ "$error": e.to_string() }),
    }
}

/// `Cx::value`, but a PPtr to a MonoBehaviour with a `shortname` becomes `item:<shortname>`.
fn value(cx: &Cx<'_, '_>, from: SectionId, v: &Value<'_>) -> Json {
    match v {
        Value::Pptr(f, p) => item_ref(cx, from, v).unwrap_or_else(|| json!([f, p])),
        Value::Array(a) => Json::Array(a.iter().map(|x| value(cx, from, x)).collect()),
        Value::Map(m) if !(m.len() == 1 && m.contains_key("guid")) => Json::Object(
            m.iter()
                .map(|(k, x)| (k.clone(), value(cx, from, x)))
                .collect::<Map<_, _>>(),
        ),
        other => cx_value(cx, other),
    }
}

fn cx_value(cx: &Cx<'_, '_>, v: &Value<'_>) -> Json {
    match v {
        Value::Int(i) => json!(i),
        Value::Float(f) => json!(f),
        Value::Bool(b) => json!(b),
        Value::Str(s) => json!(s),
        Value::Bytes(b) => json!(b.len()),
        Value::Map(m) => {
            let guid = m.get("guid").and_then(Value::as_str).unwrap_or("");
            json!(cx.cat.manifest.path_of(guid).unwrap_or_default())
        }
        _ => Json::Null,
    }
}

fn item_ref(cx: &Cx<'_, '_>, from: SectionId, v: &Value<'_>) -> Option<Json> {
    let at = cx.res.resolve(from, v.as_asset_ref()?).ok().flatten()?;
    let f = behaviour::fields(cx.res, at).ok()?;
    let name = f.get("shortname")?.as_str()?;
    Some(json!(format!("item:{name}")))
}

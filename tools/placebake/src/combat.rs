//! `--combat-out FILE`: what the damage model reads from the bundles that the truth dump lacks —
//! every `SkeletonProperties` (bone GameObject name → `HitArea`, the key `FindBone` hashes),
//! every `ArmorProperties` area, and per construction prefab its `DirectionProperties` (pose,
//! bounds, extra protection) and `WeakpointProperties` (pose, roof flag). Format:
//! docs/server/COMBAT.md § Data.

use rsf_assets::typed::GameObject;
use rsf_assets::{Located, Resolver, SectionId, Value, behaviour};
use serde_json::{Value as Json, json};

use crate::walk::Node;

fn name_of(v: &Value<'_>) -> String {
    v.get("m_Name")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

/// The `m_Name` of the asset a PPtr field points at ("" when null or unresolved).
fn referenced_name(res: &Resolver<'_>, from: SectionId, v: Option<&Value<'_>>) -> String {
    let Some(r) = v.and_then(Value::as_asset_ref) else {
        return String::new();
    };
    res.resolve(from, r)
        .ok()
        .flatten()
        .and_then(|at| behaviour::fields(res, at).ok())
        .map(|f| name_of(&f))
        .unwrap_or_default()
}

fn game_object_name(res: &Resolver<'_>, from: SectionId, v: Option<&Value<'_>>) -> Option<String> {
    let at = res.resolve(from, v?.as_asset_ref()?).ok().flatten()?;
    let go: GameObject = res.typed(at).ok()?;
    Some(go.name.into_owned())
}

fn skeleton(res: &Resolver<'_>, at: Located<'_>) -> Option<Json> {
    let f = behaviour::fields(res, at).ok()?;
    let bones: Vec<Json> = f
        .get("bones")?
        .as_array()?
        .iter()
        .map(|b| {
            json!({
                "bone": game_object_name(res, at.section, b.get("bone")),
                "boneName": b.get("boneName").and_then(Value::as_str),
                "area": b.get("area").and_then(Value::as_i64),
            })
        })
        .collect();
    Some(json!({ "name": name_of(&f), "bones": bones }))
}

fn damage_properties(res: &Resolver<'_>, at: Located<'_>) -> Option<Json> {
    let f = behaviour::fields(res, at).ok()?;
    let bones: Vec<Json> = f
        .get("bones")?
        .as_array()?
        .iter()
        .map(|b| {
            json!({
                "area": b.get("area").and_then(Value::as_i64),
                "damage": b.get("damage").and_then(Value::as_f64),
            })
        })
        .collect();
    let fallback = referenced_name(res, at.section, f.get("fallback"));
    Some(json!({ "name": name_of(&f), "fallback": fallback, "bones": bones }))
}

fn sorted(mut v: Vec<Json>) -> Json {
    let by_name = |v: &Json| v["name"].as_str().unwrap_or_default().to_owned();
    v.sort_by_key(by_name);
    v.dedup_by_key(|v| by_name(v));
    Json::Array(v)
}

/// (`skeletons`, `armor`, `damage`): every SkeletonProperties, ArmorProperties and
/// DamageProperties asset, sorted by name.
pub fn assets(res: &Resolver<'_>) -> (Json, Json, Json) {
    let (mut skeletons, mut armor, mut damage) = (Vec::new(), Vec::new(), Vec::new());
    let scripts = ["SkeletonProperties", "ArmorProperties", "DamageProperties"];
    for id in res.ids() {
        let Ok(found) = behaviour::in_section(res, id, &scripts) else {
            continue;
        };
        for b in found {
            if b.script.ends_with("SkeletonProperties") {
                skeletons.extend(skeleton(res, b.at));
            } else if b.script.ends_with("DamageProperties") {
                damage.extend(damage_properties(res, b.at));
            } else if let Ok(f) = behaviour::fields(res, b.at) {
                armor.push(
                    json!({ "name": name_of(&f), "area": f.get("area").and_then(Value::as_i64) }),
                );
            }
        }
    }
    (sorted(skeletons), sorted(armor), sorted(damage))
}

fn pose(n: &Node<'_>) -> Json {
    json!({ "pos": n.pose.pos, "rot": n.pose.rot })
}

/// A construction's DirectionProperties and WeakpointProperties, `None` when it has neither.
pub fn prefab(res: &Resolver<'_>, path: &str, id: u64, nodes: &[Node<'_>]) -> Option<Json> {
    let mut directions = Vec::new();
    let mut weakpoints = Vec::new();
    for n in nodes {
        for (ty, at) in &n.behaviours {
            let Ok(f) = behaviour::fields(res, *at) else {
                continue;
            };
            let mut j = pose(n);
            match ty.as_str() {
                "DirectionProperties" => {
                    let b = f.get("bounds");
                    let v3 = |key: &str| {
                        let c = b.and_then(|b| b.get(key));
                        let c = |k: &str| c.and_then(|c| c.get(k)).and_then(Value::as_f64);
                        json!([c("x"), c("y"), c("z")])
                    };
                    j["center"] = v3("m_Center");
                    j["extents"] = v3("m_Extent");
                    j["extraProtection"] =
                        json!(referenced_name(res, at.section, f.get("extraProtection")));
                    directions.push(j);
                }
                "WeakpointProperties" => {
                    j["blockWhenRoofAttached"] =
                        json!(f.get("BlockWhenRoofAttached").and_then(Value::as_i64) == Some(1));
                    weakpoints.push(j);
                }
                _ => {}
            }
        }
    }
    if directions.is_empty() && weakpoints.is_empty() {
        return None;
    }
    Some(
        json!({ "path": path, "prefabID": id, "directions": directions, "weakpoints": weakpoints }),
    )
}

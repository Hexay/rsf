//! `--weapons-out FILE` (with `--entities <truth>/entities.json`): what thrown and launched
//! explosives fly with, which the truth dump lacks — per `TimedExplosive` prefab the root's
//! `ServerProjectile` fields (rockets), its `Rigidbody` (mass, drag, gravity) and the root's
//! colliders. Format: docs/server/COMBAT.md § Explosives.

use rsf_assets::serialized::CLASS_MONOBEHAVIOUR;
use rsf_assets::typed::GameObject;
use rsf_assets::{Located, Resolver, behaviour};
use serde_json::{Value as Json, json};

use crate::json::Cx;

/// Unity class ids of the native components read here.
const RIGIDBODY: i32 = 54;
const BOX_COLLIDER: i32 = 65;
const SPHERE_COLLIDER: i32 = 135;
const CAPSULE_COLLIDER: i32 = 136;

fn root(cx: &Cx<'_, '_>, at: Located<'_>) -> Option<Json> {
    let res: &Resolver<'_> = cx.res;
    let go: GameObject = res.typed(at).ok()?;
    let mut out = json!({ "layer": go.layer });
    let mut colliders = Vec::new();
    for c in &go.components {
        let Some(comp) = res.resolve(at.section, *c).ok().flatten() else {
            continue;
        };
        match comp.object.class_id {
            CLASS_MONOBEHAVIOUR => {
                let script = behaviour::behaviour(res, comp)
                    .ok()
                    .flatten()
                    .map(|b| b.script);
                if script.as_deref().is_some_and(|s| s.ends_with("ServerProjectile")) {
                    out["serverProjectile"] = cx.fields(comp);
                    out["serverProjectileType"] = json!(script);
                }
            }
            RIGIDBODY => out["rigidbody"] = cx.fields(comp),
            BOX_COLLIDER | SPHERE_COLLIDER | CAPSULE_COLLIDER => {
                let mut f = cx.fields(comp);
                f["$class"] = json!(comp.object.class_id);
                colliders.push(f);
            }
            _ => {}
        }
    }
    out["colliders"] = Json::Array(colliders);
    Some(out)
}

/// Every truth `TimedExplosive` and `ThrownBoomerang`, as found in the bundles.
pub fn bake(cx: &Cx<'_, '_>, entities: &Json) -> (Json, Vec<String>) {
    let mut prefabs = Vec::new();
    let mut missing = Vec::new();
    for e in entities.as_array().into_iter().flatten() {
        let chain = e["typeChain"].as_array().into_iter().flatten();
        if !chain.filter_map(Json::as_str).any(|t| matches!(t, "TimedExplosive" | "ThrownBoomerang")) {
            continue;
        }
        let path = e["path"].as_str().unwrap_or_default().to_ascii_lowercase();
        let Some(at) = cx.cat.find(&path) else {
            missing.push(path);
            continue;
        };
        let Some(mut j) = root(cx, at) else {
            missing.push(path);
            continue;
        };
        j["path"] = json!(path);
        j["prefabID"] = e["prefabID"].clone();
        prefabs.push(j);
    }
    (Json::Array(prefabs), missing)
}

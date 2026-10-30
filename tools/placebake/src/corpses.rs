//! `--corpses-out FILE` (with `--entities`): the collider `BaseCorpse.SetupRigidBody` adds at
//! runtime to a corpse whose root has none — its `prefabRagdoll`'s `Ragdoll.primaryBody`
//! BoxCollider (`size`, `center`) — and the corpse root's layer. Format: docs/server/COMBAT.md.

use rsf_assets::serialized::CLASS_MONOBEHAVIOUR;
use rsf_assets::typed::GameObject;
use rsf_assets::{Located, behaviour};
use serde_json::{Value as Json, json};

use crate::json::Cx;

const BOX_COLLIDER: i32 = 65;
/// Unity's Collider subclasses (mesh, box, sphere, capsule, wheel, terrain).
const COLLIDERS: &[i32] = &[64, 65, 135, 136, 146, 154];

fn components<'r>(cx: &'r Cx<'_, '_>, go_at: Located<'r>) -> Vec<Located<'r>> {
    let Ok(go) = cx.res.typed::<GameObject>(go_at) else {
        return Vec::new();
    };
    go.components
        .iter()
        .filter_map(|c| cx.res.resolve(go_at.section, *c).ok().flatten())
        .collect()
}

/// The ragdoll prefab's `Ragdoll.primaryBody` (a Rigidbody) → its GameObject's BoxCollider.
fn primary_box(cx: &Cx<'_, '_>, ragdoll: &str) -> Option<Json> {
    let root = cx.cat.find(&ragdoll.to_ascii_lowercase())?;
    let script = components(cx, root).into_iter().find(|c| {
        c.object.class_id == CLASS_MONOBEHAVIOUR
            && behaviour::behaviour(cx.res, *c)
                .ok()
                .flatten()
                .is_some_and(|b| b.script.ends_with("Ragdoll"))
    })?;
    let fields = behaviour::fields(cx.res, script).ok()?;
    let body = cx.res.resolve(script.section, fields.get("primaryBody")?.as_asset_ref()?).ok()??;
    let body_fields = behaviour::fields(cx.res, body).ok()?;
    let go = cx.res.resolve(body.section, body_fields.get("m_GameObject")?.as_asset_ref()?).ok()??;
    let name = cx.res.typed::<GameObject>(go).ok()?.name.to_string();
    let bx = components(cx, go).into_iter().find(|c| c.object.class_id == BOX_COLLIDER)?;
    let mut f = cx.fields(bx);
    f["node"] = json!(name);
    Some(f)
}

/// Every truth entity whose type chain has `BaseCorpse`.
pub fn bake(cx: &Cx<'_, '_>, entities: &Json) -> Vec<Json> {
    let mut out = Vec::new();
    for e in entities.as_array().into_iter().flatten() {
        let chain = e["typeChain"].as_array().into_iter().flatten();
        if !chain.filter_map(Json::as_str).any(|t| t == "BaseCorpse") {
            continue;
        }
        let path = e["path"].as_str().unwrap_or_default().to_ascii_lowercase();
        let Some(root) = cx.cat.find(&path) else {
            continue;
        };
        let Ok(go) = cx.res.typed::<GameObject>(root) else {
            continue;
        };
        let has_collider = components(cx, root)
            .iter()
            .any(|c| COLLIDERS.contains(&c.object.class_id));
        let ragdoll = e["fields"]["prefabRagdoll"].as_str();
        out.push(json!({
            "path": path, "prefabID": e["prefabID"], "layer": go.layer, "hasCollider": has_collider,
            "prefabRagdoll": ragdoll, "primaryBox": ragdoll.and_then(|r| primary_box(cx, r)),
        }));
    }
    out
}

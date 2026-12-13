//! A loaded prefab as a uioracle scenario (docs/client/UI-PORT.md § Vectors): `Prefab.Layout` for the uGUI /
//! Rust.UI half, `FlexElementBase.PerformLayout` for the Flexbox half. Unported components are left out; their
//! nodes stay, so both sides walk the same hierarchy.

use serde_json::{Map, Value as Json, json};

use crate::instantiate::{flex_comp, root_scaler};
use crate::model::{PComp, PNode, Prefab};
use crate::value::float_json;

/// The screens a scenario lays the prefab out at: `pre`, then one step each.
pub const SCREENS: [[f32; 2]; 4] = [[1920.0, 1080.0], [1280.0, 720.0], [3840.0, 2160.0], [1280.0, 1024.0]];

fn pair(v: [f32; 2]) -> Json {
    json!([float_json(v[0]), float_json(v[1])])
}

fn node(n: &PNode) -> Map<String, Json> {
    let mut o = Map::new();
    o.insert("p".to_string(), json!(n.parent.map_or(-1, |p| p as i64)));
    o.insert("name".to_string(), json!(n.name));
    if !n.active {
        o.insert("active".to_string(), json!(false));
    }
    let rt = &n.rt;
    o.insert(
        "rt".to_string(),
        json!({ "anchorMin": pair(rt.anchor_min), "anchorMax": pair(rt.anchor_max), "pivot": pair(rt.pivot), "sizeDelta": pair(rt.size_delta), "anchoredPosition": pair(rt.anchored_position), "localScale": pair(rt.local_scale) }),
    );
    o
}

fn component(c: &PComp, with_spacing: bool) -> Map<String, Json> {
    let mut o = Map::new();
    o.insert("t".to_string(), json!(c.class));
    if !c.fields.is_empty() {
        // CanvasGroup's state is native: properties, not fields.
        o.insert(if c.class == "CanvasGroup" { "set" } else { "f" }.to_string(), Json::Object(c.fields.clone()));
    }
    if !c.enabled {
        o.insert("enabled".to_string(), json!(false));
    }
    if let Some(text) = c.text {
        let mut shim = json!({ "w": float_json(text.width), "h": float_json(text.line_height) });
        if with_spacing {
            shim["s"] = float_json(text.spacing);
        }
        o.insert("text".to_string(), shim);
    }
    o
}

fn steps(key: &str) -> Json {
    SCREENS[1..].iter().map(|s| json!({ key: pair(*s) })).collect()
}

pub fn layout(prefab: &Prefab) -> Json {
    let mut nodes: Vec<Json> = prefab
        .nodes
        .iter()
        .map(|n| {
            let mut o = node(n);
            o.insert("c".to_string(), n.slots().map(|c| Json::Object(component(c, true))).collect());
            Json::Object(o)
        })
        .collect();
    if let Some(scaler) = root_scaler(prefab) {
        nodes[0]["scaler"] = json!({ "f": scaler.fields, "world": prefab.world });
    }
    json!({
        "fn": "Prefab.Layout",
        "src": format!("prefab:{}", prefab.path),
        "pre": { "screen": pair(SCREENS[0]), "styles": prefab.styles, "nodes": nodes },
        "steps": steps("screen"),
    })
}

/// Node 0 at the first screen's size; a step resizes it.
pub fn flex(prefab: &Prefab) -> Json {
    let nodes: Vec<Json> = prefab
        .nodes
        .iter()
        .enumerate()
        .map(|(id, n)| {
            let mut o = node(n);
            if id == 0 {
                o["rt"]["sizeDelta"] = pair(SCREENS[0]);
            }
            if let Some(c) = flex_comp(n) {
                o.extend(component(c, false));
            }
            Json::Object(o)
        })
        .collect();
    json!({
        "fn": "FlexElementBase.PerformLayout",
        "src": format!("prefab-flex:{}", prefab.path),
        "pre": { "nodes": nodes },
        "steps": steps("size"),
    })
}

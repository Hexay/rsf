//! A loaded prefab as a uioracle scenario (docs/client/UI-PORT.md § Vectors): `Prefab.Layout` for the uGUI /
//! Rust.UI half, `FlexElementBase.PerformLayout` for the Flexbox half. Unported components are left out; their
//! nodes stay, so both sides walk the same hierarchy.

use serde_json::{Map, Value as Json, json};

use crate::instantiate::{flex_comp, root_scaler};
use crate::model::{PComp, PNode, Port, Prefab};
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
        "pre": { "screen": pair(SCREENS[0]), "styles": prefab.styles, "textures": prefab.textures, "sprites": prefab.sprites, "nodes": nodes },
        "steps": steps("screen"),
    })
}

/// `Prefab.Layout`'s scene at the first screen, for the renderers' state after it (`rsf_uiload::draw`).
pub fn graphics(prefab: &Prefab) -> Json {
    let mut scenario = layout(prefab);
    scenario["fn"] = json!("Prefab.Graphics");
    scenario["src"] = json!(format!("prefab-graphics:{}", prefab.path));
    scenario["steps"] = json!([]);
    scenario
}

/// Frame times of the transition scenario: every transition switched on before the first, toggled before the sixth.
pub const TRANSITION_FRAMES: [f32; 8] = [0.015_625, 0.0625, 0.125, 0.25, 1.0, 0.015_625, 0.125, 1.0];
pub const TRANSITION_TOGGLE_AT: usize = 5;

/// The Flexbox half at the first screen with its FlexTransitions, as uioracle's `transition` kind runs them.
pub fn transition(prefab: &Prefab) -> Json {
    let mut scenario = flex(prefab);
    let of_node = |n: usize, node: &PNode| -> Vec<Json> {
        let transitions = node.comps.iter().filter(|c| c.port == Port::Transition);
        transitions
            .map(|c| {
                let defs: Vec<Json> = c.fields.get("Transitions").and_then(Json::as_array).into_iter().flatten().filter_map(Json::as_object).map(|d| {
                    let mut f = d.clone();
                    let object = f.remove("Object").unwrap_or_else(|| json!(-1));
                    json!({ "o": object, "f": f })
                }).collect();
                json!({ "n": n, "play": c.fields.get("_playOnAwake") == Some(&json!(true)), "enabled": c.enabled, "defs": defs })
            })
            .collect()
    };
    let transitions: Vec<Json> = prefab.nodes.iter().enumerate().flat_map(|(n, node)| of_node(n, node)).collect();
    let steps: Vec<Json> = TRANSITION_FRAMES.iter().enumerate().map(|(i, dt)| {
        let op = match i {
            0 => Some(json!(["SwitchState", true])),
            TRANSITION_TOGGLE_AT => Some(json!(["ToggleState"])),
            _ => None,
        };
        let ops: Vec<Json> = op.iter().flat_map(|op| (0..transitions.len()).map(move |t| {
            let mut call = vec![json!(t)];
            call.extend(op.as_array().into_iter().flatten().cloned());
            Json::Array(call)
        })).collect();
        json!({ "dt": float_json(*dt), "ops": ops })
    }).collect();
    scenario["fn"] = json!("FlexTransition.SwitchState");
    scenario["src"] = json!(format!("prefab-transition:{}", prefab.path));
    scenario["pre"]["transitions"] = Json::Array(transitions);
    scenario["steps"] = Json::Array(steps);
    scenario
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

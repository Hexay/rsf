//! The loader's install-free half: a hand-made prefab through settle, export and replay.
#![allow(clippy::unwrap_used)]

use serde_json::{Map, Value as Json, json};

use crate::model::{PComp, PNode, Port, Prefab, Rt, Stats};
use crate::ported::port_of;
use crate::scenario::SCREENS;
use crate::value::{float_json, float_of};
use crate::{replay, scenario, settle};

fn comp(script: &str, fields: Json) -> PComp {
    let fields = fields.as_object().cloned().unwrap_or_else(Map::new);
    PComp { class: script.rsplit('.').next().unwrap().to_string(), script: script.to_string(), assembly: "x".to_string(), enabled: true, port: port_of(script), fields, text: None }
}

fn node(parent: Option<usize>, size: [f32; 2], comps: Vec<PComp>) -> PNode {
    let rt = Rt { anchor_min: [0.0, 1.0], anchor_max: [0.0, 1.0], pivot: [0.0, 1.0], size_delta: size, anchored_position: [0.0; 2], local_scale: [1.0; 2] };
    PNode { parent, name: String::new(), active: true, rt, comps }
}

/// A canvas root, a vertical group with two rows, and a Button whose graphic sits behind an unported component.
fn prefab() -> Prefab {
    let group = json!({ "m_Spacing": 4, "m_ChildControlHeight": 1, "m_ChildForceExpandHeight": 0, "m_Unknown": 7 });
    let button = json!({ "m_TargetGraphic": { "$c": [4, 1] }, "m_Interactable": 1, "m_OnClick": { "calls": [] } });
    let orphan = json!({ "m_TargetGraphic": { "$c": [4, 0] } });
    let nodes = vec![
        node(None, [0.0; 2], vec![comp("Canvas", json!({}))]),
        node(Some(0), [200.0, 300.0], vec![comp("UnityEngine.UI.VerticalLayoutGroup", group)]),
        node(Some(1), [200.0, 10.0], vec![comp("UnityEngine.UI.LayoutElement", json!({ "m_PreferredHeight": 30 }))]),
        node(Some(1), [200.0, 10.0], vec![comp("UnityEngine.UI.LayoutElement", json!({ "m_PreferredHeight": "0x42200000" }))]),
        node(Some(0), [50.0, 50.0], vec![comp("Tooltip", json!({})), comp("UnityEngine.UI.Image", json!({})), comp("UnityEngine.UI.Button", button), comp("UnityEngine.UI.Button", orphan)]),
    ];
    let mut prefab = Prefab { path: "test".to_string(), nodes, host: false, world: false, styles: Vec::new(), sprites: Vec::new(), textures: Vec::new(), handles: crate::assets::Handles::default(), canvas_sorting: Vec::new(), stats: Stats::default() };
    settle::settle(&mut prefab);
    prefab
}

#[test]
fn floats_keep_their_bits() {
    for f in [0.0, -0.0, 1.5, 30.0, -7.0, f32::INFINITY, f32::NAN, 1e30, 16_777_216.0] {
        assert_eq!(float_of(&float_json(f)).unwrap().to_bits(), f.to_bits(), "{f}");
    }
    assert_eq!(float_json(30.0), json!(30));
    assert_eq!(float_json(-0.0), json!("0x80000000"));
}

#[test]
fn settle_keeps_what_the_port_reads() {
    let prefab = prefab();
    let group = &prefab.nodes[1].comps[0].fields;
    assert_eq!(Json::Object(group.clone()), json!({ "m_Spacing": 4, "m_ChildControlHeight": true, "m_ChildForceExpandHeight": false }));
    let node = &prefab.nodes[4];
    assert_eq!(node.comps[0].port, Port::Opaque);
    // The Image is component 1 of the node and slot 0 of its ported ones.
    assert_eq!(Json::Object(node.comps[2].fields.clone()), json!({ "m_TargetGraphic": [4, 0], "m_Interactable": true }));
    assert_eq!(node.comps[3].fields["m_TargetGraphic"], json!(-1));
    assert_eq!(prefab.stats.refs["component of an unported class (null in the tree)"], 1);
}

#[test]
fn export_and_replay_agree_on_the_shape() {
    let prefab = prefab();
    let scenario = scenario::layout(&prefab);
    let nodes = scenario["pre"]["nodes"].as_array().unwrap();
    assert_eq!(nodes.len(), 5);
    assert_eq!(nodes[4]["c"].as_array().unwrap().len(), 3);
    assert_eq!(scenario["steps"].as_array().unwrap().len(), SCREENS.len() - 1);
    let (post, logged) = replay::layout(&prefab, &SCREENS);
    assert_eq!((post.len(), post[0].len(), logged), (SCREENS.len(), 5, 0));
    let field = |record: &str, i: usize| f32::from_bits(u32::from_str_radix(&record[i * 8..i * 8 + 8], 16).unwrap());
    // rect.width / rect.height of the root: the screen; sizeDelta.y of the rows: their preferred heights.
    assert_eq!((field(&post[1][0], 10), field(&post[1][0], 11)), (1280.0, 720.0));
    assert_eq!((field(&post[0][2], 3), field(&post[0][3], 3)), (30.0, 40.0));
    // anchoredPosition.y of the second row: below the first and the spacing.
    assert_eq!(field(&post[0][3], 1), -34.0);
}

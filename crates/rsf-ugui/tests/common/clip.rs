//! uioracle's `clip` scenarios (ClipGen / ClipKind): RectMask2D clip rects and what graphics are told, with
//! `ClipperRegistry.Cull` run once per pass and no frame.

use rsf_ugui::*;
use serde_json::Value;

use super::controls::hex;
use super::{apply, build_with, flag, float, int, list, node};

fn padding(v: &Value) -> [f32; 4] {
    ["x", "y", "z", "w"].map(|k| float(&v[k]))
}

fn softness(v: &Value) -> [i32; 2] {
    ["m_X", "m_Y"].map(|k| int(&v[k]))
}

fn component(c: &Value) -> Component {
    let set = |name: &str| c.get("set").and_then(|set| set.get(name));
    let field = |name: &str| super::fields(c).find(|(field, _)| field.as_str() == name).map(|(_, v)| v);
    let kind = match c["t"].as_str().unwrap() {
        "Canvas" => Kind::Canvas(Canvas { world_space: set("renderMode").is_some_and(|m| int(m) == 2), ..Canvas::default() }),
        "CanvasGroup" => Kind::CanvasGroup(CanvasGroup { alpha: set("alpha").map_or(1.0, float), ignore_parent_groups: set("ignoreParentGroups").is_some_and(flag), ..CanvasGroup::default() }),
        "RectMask2D" => Kind::RectMask2D(RectMask2D::new(field("m_Padding").map_or([0.0; 4], padding), field("m_Softness").map_or([0; 2], softness))),
        "Image" => {
            let mut graphic = Graphic::default();
            graphic.maskable = field("m_Maskable").is_none_or(flag);
            Kind::Graphic(graphic)
        }
        other => panic!("component {other}"),
    };
    let mut component = Component::new(kind);
    component.enabled = c.get("enabled").is_none_or(flag);
    component
}

fn rect(r: Rect) -> String {
    [r.x, r.y, r.width, r.height].map(hex).concat()
}

/// `ClipKind.Pass`
fn pass(ui: &mut Ui, moved: bool) -> Vec<String> {
    // ClipKind counts the cull changes of the pass itself, not those a step's writes made.
    ui.clip.graphics.values_mut().for_each(|g| g.culls = 0);
    ui.renderers_still = !moved;
    ui.clipper_registry_cull();
    let mut record = Vec::new();
    for n in 0..ui.nodes.len() {
        for index in 0..ui.nodes[n].components.len() {
            match &ui.nodes[n].components[index].kind {
                Kind::RectMask2D(_) => {
                    let canvas = ui.clip.mask_canvas(ui, n);
                    let m = &ui.clip.masks[&n];
                    let clippers: Vec<String> = m.clippers.iter().map(usize::to_string).collect();
                    let root = canvas.and_then(|canvas| ui.clip.root_canvas(ui, canvas));
                    record.push(format!("M{}{}{}{},{};{}", rect(canvas_rect(ui, n, canvas)), rect(mask_root_canvas_rect(ui, n, root)), rect(m.last_clip_rect_canvas_space), m.softness[0], m.softness[1], clippers.join(",")));
                }
                Kind::Graphic(_) => {
                    let canvas = ui.graphic_canvas(CompId { node: n, index });
                    let root = graphic_root_canvas_rect(ui, n, canvas.and_then(|canvas| ui.clip.root_canvas(ui, canvas)));
                    let g = ui.clip.graphics.get_mut(&n).unwrap();
                    let state = g.clip_rect.map_or("0".to_owned(), |r| format!("1{}", rect(r))) + &hex(g.clip_softness[0]) + &hex(g.clip_softness[1]);
                    record.push(format!("G{};{state};{};{};{}", g.parent_mask.map_or(-1, |m| m as i64), g.clip_calls, g.culls, rect(root)));
                    g.clip_calls = 0;
                }
                _ => {}
            }
        }
    }
    record
}

pub fn replay(scenario: &Value) -> Vec<Vec<String>> {
    let mut ui = Ui::new();
    build_with(&mut ui, scenario, component);
    // How often a renderer heard of a mask before the first pass hangs on the enable order; ClipKind records later calls only.
    ui.clip.graphics.values_mut().for_each(|g| g.clip_calls = 0);
    let mut post = vec![pass(&mut ui, true)];
    for step in scenario["steps"].as_array().unwrap() {
        apply(&mut ui, step);
        for o in list(step, "ops") {
            let c = CompId { node: node(&o[0]), index: node(&o[1]) };
            match o[2].as_str().unwrap() {
                "padding" => ui.rect_mask_set_padding(c, padding(&o[3])),
                "softness" => ui.rect_mask_set_softness(c, softness(&o[3])),
                "UpdateClipSoftness" => ui.rect_mask_update_clip_softness(c),
                "alpha" => ui.canvas_group_set_alpha(c, float(&o[3])),
                "maskable" => ui.graphic_set_maskable(c, flag(&o[3])),
                other => panic!("op {other}"),
            }
        }
        post.push(pass(&mut ui, step.get("moved").is_none_or(flag)));
    }
    post
}

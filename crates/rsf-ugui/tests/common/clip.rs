//! uioracle's `clip` scenarios (ClipGen / ClipKind): RectMask2D clip rects and what graphics are told.

use rsf_ugui::*;
use serde_json::{Value, json};

use super::controls::hex;
use super::{apply, build, fields, flag, float, int, list, node};

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Canvas,
    Group,
    Mask,
    Image,
}

fn padding(v: &Value) -> [f32; 4] {
    ["x", "y", "z", "w"].map(|k| float(&v[k]))
}

fn softness(v: &Value) -> [i32; 2] {
    ["m_X", "m_Y"].map(|k| int(&v[k]))
}

fn comp(clip: &mut Clipping, n: NodeId, c: &Value) -> Kind {
    let enabled = c.get("enabled").is_none_or(flag);
    match c["t"].as_str().unwrap() {
        "Canvas" => {
            let mode = c.get("set").and_then(|set| set.get("renderMode")).map_or(0, int);
            clip.canvases.insert(n, ClipCanvas { screen_space: mode != 2, override_sorting: false });
            Kind::Canvas
        }
        "CanvasGroup" => {
            let set = &c["set"];
            clip.groups.insert(n, ClipGroup { enabled, alpha: float(&set["alpha"]), ignore_parent_groups: set.get("ignoreParentGroups").is_some_and(flag) });
            Kind::Group
        }
        "RectMask2D" => {
            let mut mask = RectMask2D::default();
            mask.enabled = enabled;
            for (name, v) in fields(c) {
                match name.as_str() {
                    "m_Padding" => mask.padding = padding(v),
                    "m_Softness" => mask.softness = softness(v),
                    _ => panic!("RectMask2D has no field {name}"),
                }
            }
            clip.masks.insert(n, mask);
            Kind::Mask
        }
        "Image" => {
            let maskable = fields(c).all(|(name, v)| {
                assert_eq!(name, "m_Maskable");
                flag(v)
            });
            clip.graphics.insert(n, Clippable { enabled, maskable, ..Clippable::default() });
            Kind::Image
        }
        other => panic!("component {other}"),
    }
}

fn rect(r: Rect) -> String {
    [r.x, r.y, r.width, r.height].map(hex).concat()
}

/// `ClipKind.Pass`
fn pass(ui: &Ui, clip: &mut Clipping, kinds: &[Vec<Kind>], moved: bool) -> Vec<String> {
    clip.cull_all(ui, moved);
    let mut record = Vec::new();
    for (n, declared) in kinds.iter().enumerate() {
        for kind in declared {
            match kind {
                Kind::Mask => {
                    let m = &clip.masks[&n];
                    let canvas = clip.mask_canvas(ui, n);
                    let clippers: Vec<String> = m.clippers.iter().map(usize::to_string).collect();
                    record.push(format!("M{}{}{}{},{};{}", rect(canvas_rect(ui, n, canvas)), rect(mask_root_canvas_rect(ui, n, canvas)), rect(m.last_clip_rect_canvas_space), m.softness[0], m.softness[1], clippers.join(",")));
                }
                Kind::Image => {
                    let root = graphic_root_canvas_rect(ui, n, clip.mask_canvas(ui, n));
                    let g = clip.graphics.get_mut(&n).unwrap();
                    let state = g.clip_rect.map_or("0".to_owned(), |r| format!("1{}", rect(r))) + &hex(g.clip_softness[0]) + &hex(g.clip_softness[1]);
                    record.push(format!("G{};{state};{};{};{}", g.parent_mask.map_or(-1, |m| m as i64), g.clip_calls, g.culls, rect(root)));
                    (g.clip_calls, g.culls) = (0, 0);
                }
                Kind::Canvas | Kind::Group => {}
            }
        }
    }
    record
}

pub fn replay(scenario: &Value) -> Vec<Vec<String>> {
    let mut bare = scenario.clone();
    let mut clip = Clipping::default();
    let mut kinds: Vec<Vec<Kind>> = Vec::new();
    for (n, declared) in bare["pre"]["nodes"].as_array_mut().unwrap().iter_mut().enumerate() {
        let declared = declared.as_object_mut().unwrap().remove("c").unwrap();
        kinds.push(declared.as_array().unwrap().iter().map(|c| comp(&mut clip, n, c)).collect());
    }
    let mut ui = build(&bare);
    for mask in clip.masks.iter().filter(|(_, m)| m.enabled).map(|(&n, _)| n).collect::<Vec<_>>() {
        clip.mask_on_enable(&ui, mask);
    }
    for graphic in clip.graphics.keys().copied().collect::<Vec<_>>() {
        clip.update_clip_parent(&ui, graphic);
        clip.graphics.get_mut(&graphic).unwrap().clip_calls = 0;
    }
    let mut post = vec![pass(&ui, &mut clip, &kinds, true)];
    for step in scenario["steps"].as_array().unwrap() {
        apply(&mut ui, &json!({ "rt": list(step, "rt") }));
        for e in list(step, "enabled") {
            let (n, value) = (node(&e[0]), int(&e[2]) != 0);
            match kinds[n][node(&e[1])] {
                Kind::Mask => clip.set_mask_enabled(&ui, n, value),
                Kind::Image => clip.set_graphic_enabled(&ui, n, value),
                Kind::Group => clip.groups.get_mut(&n).unwrap().enabled = value,
                Kind::Canvas => panic!("a Canvas stays enabled"),
            }
        }
        for o in list(step, "ops") {
            let n = node(&o[0]);
            match (kinds[n][node(&o[1])], o[2].as_str().unwrap()) {
                (Kind::Mask, "padding") => clip.set_padding(&ui, n, padding(&o[3])),
                (Kind::Mask, "softness") => clip.set_softness(&ui, n, softness(&o[3])),
                (Kind::Mask, "UpdateClipSoftness") => clip.update_clip_softness(&ui, n),
                (Kind::Group, "alpha") => clip.groups.get_mut(&n).unwrap().alpha = float(&o[3]),
                (Kind::Image, "maskable") => clip.graphics.get_mut(&n).unwrap().maskable = flag(&o[3]),
                (_, other) => panic!("op {other}"),
            }
        }
        post.push(pass(&ui, &mut clip, &kinds, step.get("moved").is_none_or(flag)));
    }
    post
}

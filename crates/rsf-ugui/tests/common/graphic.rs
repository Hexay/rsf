//! uioracle's `graphic` scenarios (GraphicGen / GraphicKind): graphics, effects and masks as components of
//! the tree, one frame per pass.

use std::collections::BTreeMap;

use rsf_ugui::*;
use serde_json::Value;

use super::controls::hex;
use super::mesh::{self, Assets};
use super::{apply, build_with, fields, flag, float, int, list, node, xy};

fn padding(v: &Value) -> [f32; 4] {
    ["x", "y", "z", "w"].map(|k| float(&v[k]))
}

fn softness(v: &Value) -> [i32; 2] {
    ["m_X", "m_Y"].map(|k| int(&v[k]))
}

fn component(c: &Value, assets: &Assets) -> Component {
    let set = |name: &str| c.get("set").and_then(|set| set.get(name));
    let kind = match c["t"].as_str().unwrap() {
        "Canvas" => Kind::Canvas(Canvas { reference_pixels_per_unit: set("referencePixelsPerUnit").map_or(100.0, float), world_space: set("renderMode").is_some_and(|m| int(m) == 2), ..Canvas::default() }),
        "CanvasGroup" => Kind::CanvasGroup(CanvasGroup { alpha: set("alpha").map_or(1.0, float), ignore_parent_groups: set("ignoreParentGroups").is_some_and(flag), ..CanvasGroup::default() }),
        "RectMask2D" => {
            let mut mask = RectMask2D::default();
            for (name, v) in super::fields(c) {
                match name.as_str() {
                    "m_Padding" => mask.padding = padding(v),
                    "m_Softness" => mask.softness = softness(v),
                    _ => panic!("RectMask2D has no field {name}"),
                }
            }
            Kind::RectMask2D(mask)
        }
        "Image" | "RawImage" => {
            let mut bare = c.clone();
            let maskable = bare.get_mut("f").and_then(Value::as_object_mut).and_then(|f| f.remove("m_Maskable")).is_none_or(|v| flag(&v));
            let (source, color) = mesh::graphic(&bare, assets);
            let mut graphic = Graphic::new(source);
            (graphic.color, graphic.maskable) = (color, maskable);
            Kind::Graphic(graphic)
        }
        "Shadow" | "Outline" | "PositionAsUV1" => Kind::MeshEffect(mesh::effect(c)),
        "FlexGraphicTransform" => {
            let mut t = GraphicTransform::default();
            for (name, v) in fields(c) {
                *transform_field(&mut t, name) = float(v);
            }
            Kind::MeshEffect(MeshEffect::GraphicTransform(t))
        }
        _ => return super::component(c),
    };
    let mut component = Component::new(kind);
    component.enabled = c.get("enabled").is_none_or(flag);
    component
}

fn transform_field<'a>(t: &'a mut GraphicTransform, name: &str) -> &'a mut f32 {
    match name {
        "OriginX" => &mut t.origin[0],
        "OriginY" => &mut t.origin[1],
        "TranslateX" => &mut t.translate[0],
        "TranslateY" => &mut t.translate[1],
        "ScaleX" => &mut t.scale[0],
        "ScaleY" => &mut t.scale[1],
        "Rotate" => &mut t.rotate,
        _ => panic!("FlexGraphicTransform has no field {name}"),
    }
}

fn op(ui: &mut Ui, c: CompId, member: &str, arg: &Value, assets: &Assets) {
    if let Kind::MeshEffect(MeshEffect::GraphicTransform(t)) = &mut ui.nodes[c.node].components[c.index].kind {
        match member {
            "SetVerticesDirty" => ui.graphic_transform_set_vertices_dirty(c),
            _ => *transform_field(t, member) = float(arg),
        }
        return;
    }
    use ImageProperty as I;
    let is_image = matches!(&ui.nodes[c.node].components[c.index].kind, Kind::Graphic(g) if g.image().is_some());
    match (&ui.nodes[c.node].components[c.index].kind, member) {
        (Kind::Graphic(_), "color") => ui.graphic_set_color(c, mesh::color(arg)),
        (Kind::Graphic(_), "maskable") => ui.graphic_set_maskable(c, flag(arg)),
        (Kind::Graphic(_), "fillAmount") => ui.image_set(c, I::FillAmount(float(arg))),
        (Kind::Graphic(_), "fillMethod") => ui.image_set(c, I::FillMethod(mesh::fill_method(arg))),
        (Kind::Graphic(_), "fillOrigin") => ui.image_set(c, I::FillOrigin(int(arg))),
        (Kind::Graphic(_), "fillClockwise") => ui.image_set(c, I::FillClockwise(flag(arg))),
        (Kind::Graphic(_), "fillCenter") => ui.image_set(c, I::FillCenter(flag(arg))),
        (Kind::Graphic(_), "type") => ui.image_set(c, I::Type(mesh::image_type(arg))),
        (Kind::Graphic(_), "preserveAspect") => ui.image_set(c, I::PreserveAspect(flag(arg))),
        (Kind::Graphic(_), "pixelsPerUnitMultiplier") => ui.image_set(c, I::PixelsPerUnitMultiplier(float(arg))),
        (Kind::Graphic(_), "sprite") => ui.image_set_sprite(c, mesh::asset(&assets.sprites, arg)),
        (Kind::Graphic(_), "overrideSprite") => ui.image_set_override_sprite(c, mesh::asset(&assets.sprites, arg)),
        (Kind::Graphic(_), "uvRect") => ui.raw_image_set_uv_rect(c, mesh::rect(arg)),
        (Kind::Graphic(_), "texture") if !is_image => ui.raw_image_set_texture(c, mesh::asset(&assets.textures, arg)),
        (Kind::MeshEffect(_), "effectDistance") => ui.shadow_set(c, ShadowProperty::EffectDistance(xy(arg))),
        (Kind::MeshEffect(_), "effectColor") => ui.shadow_set(c, ShadowProperty::EffectColor(mesh::color(arg))),
        (Kind::MeshEffect(_), "useGraphicAlpha") => ui.shadow_set(c, ShadowProperty::UseGraphicAlpha(flag(arg))),
        (Kind::RectMask2D(_), "padding") => ui.rect_mask_set_padding(c, padding(arg)),
        (Kind::RectMask2D(_), "softness") => ui.rect_mask_set_softness(c, softness(arg)),
        (Kind::CanvasGroup(_), "alpha") => ui.canvas_group_set_alpha(c, float(arg)),
        (_, other) => panic!("op {other}"),
    }
}

fn rect(r: Rect) -> String {
    [r.x, r.y, r.width, r.height].map(hex).concat()
}

/// Per (node, component): the meshes, materials, clears and clip calls a graphic's renderer had got by the last pass.
type Seen = BTreeMap<(usize, usize), [u32; 4]>;

/// `GraphicKind.Pass`
fn pass(ui: &mut Ui, seen: &mut Seen, moved: bool) -> Vec<String> {
    ui.renderers_still = !moved;
    let mut record = super::pass(ui);
    for n in 0..ui.nodes.len() {
        for index in 0..ui.nodes[n].components.len() {
            let c = CompId { node: n, index };
            match &ui.nodes[n].components[index].kind {
                Kind::RectMask2D(_) => {
                    let canvas = ui.clip.mask_canvas(ui, n);
                    let m = &ui.clip.masks[&n];
                    let clippers: Vec<String> = m.clippers.iter().map(usize::to_string).collect();
                    record.push(format!("M{}{}{}{},{};{}", rect(canvas_rect(ui, n, canvas)), rect(mask_root_canvas_rect(ui, n, canvas)), rect(m.last_clip_rect_canvas_space), m.softness[0], m.softness[1], clippers.join(",")));
                }
                Kind::Graphic(g) => {
                    let clip = ui.clip.graphics.get(&n).cloned().unwrap_or_default();
                    let now = [g.rendered.meshes, g.rendered.materials, g.rendered.clears, clip.clip_calls];
                    let was = seen.insert((n, index), now).unwrap_or_default();
                    let texture = g.rendered.texture.map_or(-2, |t| if t.id == u32::MAX { -1 } else { i64::from(t.id) });
                    let clipped = clip.clip_rect.map_or("0".to_owned(), |r| format!("1{}", rect(r))) + &hex(clip.clip_softness[0]) + &hex(clip.clip_softness[1]);
                    let mesh = match &g.rendered.mesh {
                        None => "-".to_owned(),
                        Some(_) if now[0] == was[0] => "=".to_owned(),
                        Some(vh) => mesh::encode(vh),
                    };
                    record.push(format!(
                        "G{}{}{};{};{};{};{texture};{};{clipped};{};{mesh}",
                        u8::from(g.verts_dirty), u8::from(g.material_dirty), u8::from(clip.cull), now[0] - was[0], now[1] - was[1], now[2] - was[2], clip.parent_mask.map_or(-1, |m| m as i64), now[3] - was[3]
                    ));
                    if let Some(image) = g.image() {
                        let reference = ui.graphic_reference_pixels_per_unit(c);
                        let size = [0, 1].map(|axis| hex(image.preferred_size(axis, reference)));
                        record.push(format!("{}{}{}{}{}{}{}", size[0], size[1], hex(image.pixels_per_unit(reference)), hex(image.fill_amount), hex(image.pixels_per_unit_multiplier), u8::from(image.has_border()), image.fill_origin));
                    }
                }
                Kind::MeshEffect(MeshEffect::Shadow(s) | MeshEffect::Outline(s)) => record.push(hex(s.effect_distance[0]) + &hex(s.effect_distance[1])),
                _ => {}
            }
        }
    }
    record
}

pub fn replay(scenario: &Value) -> (Vec<Vec<String>>, Ui) {
    let assets = mesh::assets(&scenario["pre"]);
    let mut ui = Ui::new();
    build_with(&mut ui, scenario, |c| component(c, &assets));
    let mut seen = Seen::new();
    let mut post = vec![pass(&mut ui, &mut seen, true)];
    for step in scenario["steps"].as_array().unwrap() {
        apply(&mut ui, step);
        for o in list(step, "ops") {
            op(&mut ui, CompId { node: node(&o[0]), index: node(&o[1]) }, o[2].as_str().unwrap(), &o[3], &assets);
        }
        post.push(pass(&mut ui, &mut seen, step.get("moved").is_none_or(flag)));
    }
    (post, ui)
}

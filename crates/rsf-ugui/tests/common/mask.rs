//! uioracle's `mask` scenarios (MaskGen / MaskKind): stencil masks over Images, one frame per pass.

use std::collections::BTreeMap;

use rsf_ugui::*;
use serde_json::Value;

use super::{apply, build_with, fields, flag, list, node};

fn component(c: &Value) -> Component {
    let field = |name: &str| fields(c).find(|(field, _)| field.as_str() == name).map(|(_, v)| v);
    let kind = match c["t"].as_str().unwrap() {
        "Canvas" => Kind::Canvas(Canvas::default()),
        "Image" => {
            let mut graphic = Graphic::default();
            graphic.maskable = field("m_Maskable").is_none_or(flag);
            Kind::Graphic(graphic)
        }
        "Mask" => Kind::Mask(Mask { show_mask_graphic: field("m_ShowMaskGraphic").is_none_or(flag) }),
        other => panic!("component {other}"),
    };
    let mut component = Component::new(kind);
    component.enabled = c.get("enabled").is_none_or(flag);
    component
}

fn describe(material: Option<Material>) -> String {
    match material {
        None => "n".to_owned(),
        Some(Material::Base) => "b".to_owned(),
        Some(Material::Stencil(s)) => format!("{},{},{},{},{},{},{}", s.stencil_id, s.operation, s.compare_function, s.read_mask, s.write_mask, s.color_mask, u8::from(s.use_alpha_clip())),
    }
}

/// `MaskKind.Pass`
fn pass(ui: &mut Ui, seen: &mut BTreeMap<(usize, usize), u32>) -> Vec<String> {
    let mut record = super::pass(ui);
    for n in 0..ui.nodes.len() {
        for (index, component) in ui.nodes[n].components.iter().enumerate() {
            let Kind::Graphic(g) = &component.kind else { continue };
            let r = &g.rendered;
            let was = seen.insert((n, index), r.materials).unwrap_or_default();
            record.push(format!(
                "S{};{};{};{};{}{};{}",
                u8::from(g.material_dirty), r.materials - was, g.masking.stencil_value, describe(r.material), u8::from(r.has_pop_instruction), r.pop_material_count, describe(r.pop_material)
            ));
        }
    }
    record
}

pub fn replay(scenario: &Value) -> (Vec<Vec<String>>, Ui) {
    let mut ui = Ui::new();
    build_with(&mut ui, scenario, component);
    let mut seen = BTreeMap::new();
    let mut post = vec![pass(&mut ui, &mut seen)];
    for step in scenario["steps"].as_array().unwrap() {
        apply(&mut ui, step);
        for o in list(step, "ops") {
            let c = CompId { node: node(&o[0]), index: node(&o[1]) };
            match o[2].as_str().unwrap() {
                "showMaskGraphic" => ui.mask_set_show_mask_graphic(c, flag(&o[3])),
                "maskable" => ui.graphic_set_maskable(c, flag(&o[3])),
                other => panic!("op {other}"),
            }
        }
        post.push(pass(&mut ui, &mut seen));
    }
    (post, ui)
}

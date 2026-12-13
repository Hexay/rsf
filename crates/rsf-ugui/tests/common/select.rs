//! uioracle's `select` scenarios (SelectGen / SelectKind): Selectables and Buttons tinting an Image under CanvasGroups.

use rsf_ugui::*;
use serde_json::Value;

use super::controls::{comp, events, hex};
use super::{apply, build_into, fields, flag, float, int, list, node};

fn color(v: &Value) -> Color {
    ["r", "g", "b", "a"].map(|channel| float(&v[channel]))
}

fn colors(v: &Value) -> ColorBlock {
    let mut block = ColorBlock::default();
    for (name, v) in v.as_object().unwrap() {
        match name.as_str() {
            "m_NormalColor" => block.normal_color = color(v),
            "m_HighlightedColor" => block.highlighted_color = color(v),
            "m_PressedColor" => block.pressed_color = color(v),
            "m_SelectedColor" => block.selected_color = color(v),
            "m_DisabledColor" => block.disabled_color = color(v),
            "m_ColorMultiplier" => block.color_multiplier = float(v),
            "m_FadeDuration" => block.fade_duration = float(v),
            _ => panic!("ColorBlock has no field {name}"),
        }
    }
    block
}

fn transition(v: &Value) -> Transition {
    [Transition::None, Transition::ColorTint, Transition::SpriteSwap, Transition::Animation][int(v) as usize]
}

pub fn kind(c: &Value, t: &str) -> Kind {
    match t {
        "Canvas" => Kind::Canvas(Canvas::default()),
        "Image" => Kind::Graphic(Graphic::default()),
        "CanvasGroup" => {
            let mut group = CanvasGroup::default();
            for (name, v) in c.get("set").and_then(Value::as_object).into_iter().flatten() {
                match name.as_str() {
                    "interactable" => group.interactable = flag(v),
                    "ignoreParentGroups" => group.ignore_parent_groups = flag(v),
                    _ => panic!("CanvasGroup has no property {name}"),
                }
            }
            Kind::CanvasGroup(group)
        }
        "Selectable" | "Button" => {
            let mut s = Selectable::default();
            s.button = t == "Button";
            for (name, v) in fields(c) {
                assert!(selectable_field(&mut s, name, v), "{t} has no field {name}");
            }
            Kind::Selectable(s)
        }
        _ => panic!("no component {t}"),
    }
}

/// One of Selectable's serialized fields, or false.
pub fn selectable_field(s: &mut Selectable, name: &str, v: &Value) -> bool {
    match name {
        "m_Interactable" => s.interactable = flag(v),
        "m_Transition" => s.transition = transition(v),
        "m_Colors" => s.colors = colors(v),
        "m_TargetGraphic" => s.target_graphic = comp(v),
        "m_Navigation" => s.navigation = super::events::navigation(v),
        _ => return false,
    }
    true
}

/// `SelectKind.Op`
fn op(ui: &mut Ui, c: CompId, member: &str, arg: &Value) {
    match (&ui.nodes[c.node].components[c.index].kind, member) {
        (Kind::CanvasGroup(_), "interactable") => ui.canvas_group_set_interactable(c, flag(arg)),
        (Kind::CanvasGroup(_), "ignoreParentGroups") => ui.canvas_group_set_ignore_parent_groups(c, flag(arg)),
        (Kind::Graphic(_), "CrossFadeColor") => ui.graphic_cross_fade_color(c, color(&arg[0]), float(&arg[1]), flag(&arg[2]), flag(&arg[3])),
        (Kind::Graphic(_), "CrossFadeAlpha") => ui.graphic_cross_fade_alpha(c, float(&arg[0]), float(&arg[1])),
        (_, "OnPointerEnter") => ui.selectable_on_pointer_inside(c, true),
        (_, "OnPointerExit") => ui.selectable_on_pointer_inside(c, false),
        (Kind::Slider(_), "OnPointerDown") => ui.slider_on_pointer_down(c, &PointerEventData { button: super::events::button(arg), ..Default::default() }),
        (_, "OnPointerDown") => ui.selectable_on_pointer_down(c, int(arg) == 0),
        (_, "OnPointerUp") => ui.selectable_on_pointer_up(c, int(arg) == 0),
        (_, "OnSelect") => ui.selectable_on_selection(c, true),
        (_, "OnDeselect") => ui.selectable_on_selection(c, false),
        (_, "interactable") => ui.selectable_set_interactable(c, flag(arg)),
        (_, "colors") => ui.selectable_set_colors(c, colors(arg)),
        (_, "transition") => ui.selectable_set_transition(c, transition(arg)),
        (_, "targetGraphic") => ui.selectable_set_target_graphic(c, comp(arg)),
        (Kind::Toggle(_), "OnPointerClick") => ui.toggle_on_pointer_click(c, int(arg) == 0),
        (Kind::Toggle(_), "OnSubmit") => ui.toggle_on_submit(c),
        (Kind::Toggle(_), "isOn") => ui.toggle_set_is_on(c, flag(arg)),
        (Kind::Selectable(_), "OnPointerClick") => ui.button_on_pointer_click(c, int(arg) == 0),
        (Kind::Selectable(_), "OnSubmit") => ui.button_on_submit(c),
        (_, other) => panic!("op {other}"),
    }
}

/// `SelectKind.State`
fn state(ui: &Ui, c: CompId) -> Option<String> {
    Some(match &ui.nodes[c.node].components[c.index].kind {
        Kind::Graphic(g) => g.renderer_color.into_iter().map(hex).collect(),
        kind if kind.is_selectable() => {
            let s = ui.selectable(c);
            let mut flags: String = s.flags().map(|f| if f { '1' } else { '0' }).into_iter().collect();
            flags.push(if s.is_interactable() { '1' } else { '0' });
            flags += &(s.current_selection_state() as u8).to_string();
            if let Kind::Toggle(toggle) = kind {
                flags.push(if toggle.is_on { '1' } else { '0' });
            }
            flags
        }
        _ => return None,
    })
}

/// `SelectKind.Pass`
fn pass(ui: &mut Ui) -> Vec<String> {
    let mut record = super::pass(ui);
    for node in 0..ui.nodes.len() {
        record.extend((0..ui.nodes[node].components.len()).filter_map(|index| state(ui, CompId { node, index })));
    }
    record.push(events(ui));
    record
}

pub fn replay(scenario: &Value) -> (Vec<Vec<String>>, Ui) {
    let mut ui = Ui::new();
    ui.unscaled_delta_time = float(&scenario["pre"]["dt"]);
    build_into(&mut ui, scenario);
    let mut post = vec![pass(&mut ui)];
    for step in scenario["steps"].as_array().unwrap() {
        ui.unscaled_delta_time = float(&step["dt"]);
        apply(&mut ui, step);
        for o in list(step, "ops") {
            op(&mut ui, CompId { node: node(&o[0]), index: node(&o[1]) }, o[2].as_str().unwrap(), &o[3]);
        }
        post.push(pass(&mut ui));
    }
    (post, ui)
}

//! uioracle's `control` scenarios (ControlGen / ControlKind): Slider, Scrollbar, Toggle, ToggleGroup.

use rsf_ugui::*;
use serde_json::Value;

use super::select::selectable_field;
use super::{apply, build, fields, flag, float, int, list, node, pass};

fn direction(v: &Value) -> Direction {
    [Direction::LeftToRight, Direction::RightToLeft, Direction::BottomToTop, Direction::TopToBottom][int(v) as usize]
}

/// A RectTransform reference: a node index, -1 = none.
pub fn rect(v: &Value) -> Option<NodeId> {
    usize::try_from(v.as_i64().unwrap()).ok()
}

/// A component reference: [node, index], -1 = none.
pub fn comp(v: &Value) -> Option<CompId> {
    v.as_array().map(|a| CompId { node: node(&a[0]), index: node(&a[1]) })
}

pub fn kind(c: &Value, t: &str) -> Kind {
    match t {
        "Slider" => {
            let mut s = Slider::default();
            for (name, v) in fields(c) {
                match name.as_str() {
                    "m_FillRect" => s.fill_rect = rect(v),
                    "m_HandleRect" => s.handle_rect = rect(v),
                    "m_Direction" => s.direction = direction(v),
                    "m_MinValue" => s.min_value = float(v),
                    "m_MaxValue" => s.max_value = float(v),
                    "m_WholeNumbers" => s.whole_numbers = flag(v),
                    "m_Value" => s.raw_value = float(v),
                    name if selectable_field(&mut s.selectable, name, v) => {}
                    _ => panic!("{t} has no field {name}"),
                }
            }
            Kind::Slider(s)
        }
        "Scrollbar" => {
            let mut s = Scrollbar::default();
            for (name, v) in fields(c) {
                match name.as_str() {
                    "m_HandleRect" => s.handle_rect = rect(v),
                    "m_Direction" => s.direction = direction(v),
                    "m_Value" => s.raw_value = float(v),
                    "m_Size" => s.size = float(v),
                    "m_NumberOfSteps" => s.number_of_steps = int(v),
                    name if selectable_field(&mut s.selectable, name, v) => {}
                    _ => panic!("{t} has no field {name}"),
                }
            }
            Kind::Scrollbar(s)
        }
        "Toggle" => {
            let mut toggle = Toggle::default();
            for (name, v) in fields(c) {
                match name.as_str() {
                    "m_Group" => toggle.group = comp(v),
                    "m_IsOn" => toggle.is_on = flag(v),
                    "toggleTransition" => toggle.fade = int(v) == 1,
                    "graphic" => toggle.graphic = comp(v),
                    name if selectable_field(&mut toggle.selectable, name, v) => {}
                    _ => panic!("{t} has no field {name}"),
                }
            }
            Kind::Toggle(toggle)
        }
        "ToggleGroup" => {
            let mut group = ToggleGroup::default();
            for (name, v) in fields(c) {
                match name.as_str() {
                    "m_AllowSwitchOff" => group.allow_switch_off = flag(v),
                    _ => panic!("{t} has no field {name}"),
                }
            }
            Kind::ToggleGroup(group)
        }
        other => panic!("component {other}"),
    }
}

/// `ControlKind.Op`
pub fn op(ui: &mut Ui, c: CompId, member: &str, arg: &Value) {
    match (&ui.nodes[c.node].components[c.index].kind, member) {
        (Kind::Slider(_), "value") => ui.slider_set_value(c, float(arg)),
        (Kind::Slider(_), "normalizedValue") => ui.slider_set_normalized_value(c, float(arg)),
        (Kind::Slider(_), "minValue") => ui.slider_set_min_value(c, float(arg)),
        (Kind::Slider(_), "maxValue") => ui.slider_set_max_value(c, float(arg)),
        (Kind::Slider(_), "wholeNumbers") => ui.slider_set_whole_numbers(c, flag(arg)),
        (Kind::Slider(_), "direction") => ui.slider_set_direction(c, direction(arg)),
        (Kind::Slider(_), "SetValueWithoutNotify") => ui.slider_set_value_without_notify(c, float(arg)),
        (Kind::Slider(_), "fillRect") => ui.slider_set_fill_rect(c, rect(arg)),
        (Kind::Slider(_), "handleRect") => ui.slider_set_handle_rect(c, rect(arg)),
        (Kind::Graphic(_), "type") => ui.image_set(c, ImageProperty::Type(super::mesh::image_type(arg))),
        (Kind::Graphic(_), "fillAmount") => ui.image_set_fill_amount(c, float(arg)),
        (Kind::Scrollbar(_), "value") => ui.scrollbar_set_value(c, float(arg)),
        (Kind::Scrollbar(_), "size") => ui.scrollbar_set_size(c, float(arg)),
        (Kind::Scrollbar(_), "numberOfSteps") => ui.scrollbar_set_number_of_steps(c, int(arg)),
        (Kind::Scrollbar(_), "direction") => ui.scrollbar_set_direction(c, direction(arg)),
        (Kind::Scrollbar(_), "SetValueWithoutNotify") => ui.scrollbar_set_value_without_notify(c, float(arg)),
        (Kind::Scrollbar(_), "handleRect") => ui.scrollbar_set_handle_rect(c, rect(arg)),
        (Kind::Toggle(_), "isOn") => ui.toggle_set_is_on(c, flag(arg)),
        (Kind::Toggle(_), "SetIsOnWithoutNotify") => ui.toggle_set_is_on_without_notify(c, flag(arg)),
        (Kind::Toggle(_), "OnSubmit") => ui.toggle_on_submit(c),
        (Kind::Toggle(_), "interactable") => ui.selectable_set_interactable(c, flag(arg)),
        (Kind::Toggle(_), "group") => ui.toggle_set_group(c, comp(arg)),
        (Kind::ToggleGroup(_), "allowSwitchOff") => ui.toggle_group_mut(c).allow_switch_off = flag(arg),
        (Kind::ToggleGroup(_), "SetAllTogglesOff") => ui.set_all_toggles_off(c, flag(arg)),
        (Kind::ToggleGroup(_), "EnsureValidState") => ui.ensure_valid_state(c),
        (_, other) => panic!("op {other} on component {c:?}"),
    }
}

pub fn hex(v: f32) -> String {
    format!("{:08x}", v.to_bits())
}

/// `ControlKind.State`
fn state(ui: &Ui, c: CompId) -> Option<String> {
    Some(match &ui.nodes[c.node].components[c.index].kind {
        Kind::Slider(s) => hex(s.raw_value) + &hex(s.value()) + &hex(s.normalized_value()),
        Kind::Scrollbar(s) => format!("{}{}{}{}", hex(s.raw_value), hex(s.value()), hex(s.size), s.number_of_steps),
        Kind::Toggle(t) => u8::from(t.is_on).to_string(),
        Kind::ToggleGroup(g) => format!("{}{}", u8::from(ui.any_toggles_on(c)), g.registered()),
        Kind::Graphic(g) => g.image().map(|image| format!("{}{}", hex(image.fill_amount), image.image_type as u8))?,
        _ => return None,
    })
}

/// The value-changed events since the last call, as the kinds' `Listen` writes them.
pub fn events(ui: &mut Ui) -> String {
    let events: Vec<String> = std::mem::take(&mut ui.events)
        .into_iter()
        .map(|e| match e {
            ValueChanged::Float(node, v) => format!("{node}={}", hex(v)),
            ValueChanged::Bool(node, v) => format!("{node}={}", u8::from(v)),
            ValueChanged::Vec2(node, v) => format!("{node}={}{}", hex(v[0]), hex(v[1])),
            ValueChanged::Click(node) => node.to_string(),
            ValueChanged::Selected(..) => unreachable!("SelectProbe is the events kind's"),
        })
        .collect();
    events.join(",")
}

/// `ControlKind.Pass`: the node records, one state per control, the events since the last pass.
fn control_pass(ui: &mut Ui) -> Vec<String> {
    let mut record = pass(ui);
    for node in 0..ui.nodes.len() {
        record.extend((0..ui.nodes[node].components.len()).filter_map(|index| state(ui, CompId { node, index })));
    }
    record.push(events(ui));
    record
}

pub fn replay(scenario: &Value) -> (Vec<Vec<String>>, Ui) {
    let mut ui = build(scenario);
    let mut post = vec![control_pass(&mut ui)];
    for step in scenario["steps"].as_array().unwrap() {
        apply(&mut ui, step);
        for o in list(step, "ops") {
            op(&mut ui, CompId { node: node(&o[0]), index: node(&o[1]) }, o[2].as_str().unwrap(), &o[3]);
        }
        post.push(control_pass(&mut ui));
    }
    (post, ui)
}

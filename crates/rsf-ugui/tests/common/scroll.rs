//! uioracle's `scroll` scenarios (ScrollGen / ScrollKind): one ScrollRect among scrollbars and layout components.

use rsf_ugui::scroll_math::MovementType;
use rsf_ugui::*;
use serde_json::Value;

use super::controls::{comp, events, hex, op as control_op, rect};
use super::{apply, build_into, fields, flag, float, int, list, node, pass, vec2, xy};

fn movement(v: &Value) -> MovementType {
    [MovementType::Unrestricted, MovementType::Elastic, MovementType::Clamped][int(v) as usize]
}

fn visibility(v: &Value) -> ScrollbarVisibility {
    [ScrollbarVisibility::Permanent, ScrollbarVisibility::AutoHide, ScrollbarVisibility::AutoHideAndExpandViewport][int(v) as usize]
}

pub fn kind(c: &Value) -> Kind {
    let mut s = ScrollRect::default();
    for (name, v) in fields(c) {
        match name.as_str() {
            "m_Content" => s.content = rect(v),
            "m_Horizontal" => s.horizontal = flag(v),
            "m_Vertical" => s.vertical = flag(v),
            "m_MovementType" => s.movement_type = movement(v),
            "m_Elasticity" => s.elasticity = float(v),
            "m_Inertia" => s.inertia = flag(v),
            "m_DecelerationRate" => s.deceleration_rate = float(v),
            // Read by nothing in the DLL.
            "m_ScrollSensitivity" => {}
            "m_Viewport" => s.viewport = rect(v),
            "m_HorizontalScrollbar" => s.scrollbars[0] = comp(v),
            "m_VerticalScrollbar" => s.scrollbars[1] = comp(v),
            "m_HorizontalScrollbarVisibility" => s.scrollbar_visibility[0] = visibility(v),
            "m_VerticalScrollbarVisibility" => s.scrollbar_visibility[1] = visibility(v),
            "m_HorizontalScrollbarSpacing" => s.scrollbar_spacing[0] = float(v),
            "m_VerticalScrollbarSpacing" => s.scrollbar_spacing[1] = float(v),
            _ => panic!("ScrollRect has no field {name}"),
        }
    }
    Kind::ScrollRect(s)
}

/// `ScrollKind.Run`'s op: a ScrollRect member, or a control's.
pub fn op(ui: &mut Ui, c: CompId, member: &str, arg: &Value) {
    if !matches!(ui.nodes[c.node].components[c.index].kind, Kind::ScrollRect(_)) {
        return control_op(ui, c, member, arg);
    }
    match member {
        "velocity" => ui.scroll_rect_mut(c).velocity = xy(arg),
        "OnScroll" => ui.scroll_on_scroll(c, vec2(arg)),
        "normalizedPosition" => ui.scroll_set_normalized_positions(c, xy(arg)),
        "horizontalNormalizedPosition" => ui.scroll_set_normalized_position(c, float(arg), 0),
        "verticalNormalizedPosition" => ui.scroll_set_normalized_position(c, float(arg), 1),
        "StopMovement" => ui.scroll_stop_movement(c),
        "movementType" => ui.scroll_rect_mut(c).movement_type = movement(arg),
        "horizontal" => ui.scroll_rect_mut(c).horizontal = flag(arg),
        "vertical" => ui.scroll_rect_mut(c).vertical = flag(arg),
        "inertia" => ui.scroll_rect_mut(c).inertia = flag(arg),
        "elasticity" => ui.scroll_rect_mut(c).elasticity = float(arg),
        "decelerationRate" => ui.scroll_rect_mut(c).deceleration_rate = float(arg),
        "content" => ui.scroll_rect_mut(c).content = rect(arg),
        "viewport" => ui.scroll_set_viewport(c, rect(arg)),
        "horizontalScrollbar" => ui.scroll_set_scrollbar(c, 0, comp(arg)),
        "verticalScrollbar" => ui.scroll_set_scrollbar(c, 1, comp(arg)),
        "horizontalScrollbarVisibility" => ui.scroll_set_scrollbar_visibility(c, 0, visibility(arg)),
        "verticalScrollbarVisibility" => ui.scroll_set_scrollbar_visibility(c, 1, visibility(arg)),
        "horizontalScrollbarSpacing" => ui.scroll_set_scrollbar_spacing(c, 0, float(arg)),
        "verticalScrollbarSpacing" => ui.scroll_set_scrollbar_spacing(c, 1, float(arg)),
        other => panic!("op {other} on a ScrollRect"),
    }
}

/// `ScrollKind.State`
fn state(ui: &Ui, c: CompId) -> Option<String> {
    Some(match &ui.nodes[c.node].components[c.index].kind {
        Kind::ScrollRect(s) => {
            let (floats, flags) = s.snapshot();
            floats.into_iter().map(hex).chain(flags.map(|f| u8::from(f).to_string())).collect()
        }
        Kind::Scrollbar(s) => hex(s.raw_value) + &hex(s.value()) + &hex(s.size),
        _ => return None,
    })
}

/// `ScrollKind.Pass`: `at` holds the frame's `dt`.
fn scroll_pass(ui: &mut Ui, at: &Value) -> Vec<String> {
    ui.unscaled_delta_time = at.get("dt").map_or(0.0, float);
    let mut record = pass(ui);
    for node in 0..ui.nodes.len() {
        record.extend((0..ui.nodes[node].components.len()).filter_map(|index| state(ui, CompId { node, index })));
    }
    record.push(ui.nodes.iter().map(|n| if n.active_self { '1' } else { '0' }).collect());
    record.push(events(ui));
    record
}

/// ScrollRect's static tuning from `pre.statics`.
pub fn tune(ui: &mut Ui, pre: &Value) {
    for (name, v) in pre.get("statics").and_then(Value::as_object).into_iter().flatten() {
        let tuning = &mut ui.scroll_tuning;
        *match name.as_str() {
            "GlobalSensitivity" => &mut tuning.global_sensitivity,
            "ScrollSpeed" => &mut tuning.scroll_speed,
            "ScrollDecay" => &mut tuning.scroll_decay,
            "ScrollMaxVelocity" => &mut tuning.scroll_max_velocity,
            other => panic!("ScrollRect has no static {other}"),
        } = float(v);
    }
}

pub fn replay(scenario: &Value) -> (Vec<Vec<String>>, Ui) {
    let pre = &scenario["pre"];
    let mut ui = Ui::new();
    tune(&mut ui, pre);
    build_into(&mut ui, scenario);
    let mut post = vec![scroll_pass(&mut ui, pre)];
    for step in scenario["steps"].as_array().unwrap() {
        apply(&mut ui, step);
        for o in list(step, "ops") {
            op(&mut ui, CompId { node: node(&o[0]), index: node(&o[1]) }, o[2].as_str().unwrap(), &o[3]);
        }
        post.push(scroll_pass(&mut ui, step));
    }
    (post, ui)
}

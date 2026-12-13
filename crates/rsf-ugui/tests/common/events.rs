//! uioracle's `events` / `nav` / `drag` scenarios (EventsKind, EventsOps): input events through the EventSystem.

use rsf_ugui::*;
use serde_json::Value;

use super::controls::{comp, hex};
use super::{apply, build_into, fields, flag, float, int, list, vec2};

pub fn navigation(v: &Value) -> Navigation {
    let mut navigation = Navigation::default();
    for (name, v) in v.as_object().unwrap() {
        match name.as_str() {
            "m_Mode" => navigation.mode = [NavigationMode::None, NavigationMode::Horizontal, NavigationMode::Vertical, NavigationMode::Automatic, NavigationMode::Explicit][int(v) as usize],
            "m_WrapAround" => navigation.wrap_around = flag(v),
            "m_SelectOnUp" => navigation.select_on_up = comp(v),
            "m_SelectOnDown" => navigation.select_on_down = comp(v),
            "m_SelectOnLeft" => navigation.select_on_left = comp(v),
            "m_SelectOnRight" => navigation.select_on_right = comp(v),
            _ => panic!("Navigation has no field {name}"),
        }
    }
    navigation
}

fn reentry(v: &Value) -> Reentry {
    [Reentry::None, Reentry::Select, Reentry::SetSelected][int(v) as usize]
}

pub fn kind(c: &Value, t: &str) -> Kind {
    match t {
        "EventSystem" => {
            let mut system = EventSystem::default();
            for (name, v) in fields(c) {
                match name.as_str() {
                    "m_FirstSelected" => system.first_selected = usize::try_from(v.as_i64().unwrap()).ok(),
                    "m_sendNavigationEvents" => system.send_navigation_events = flag(v),
                    "m_DragThreshold" => system.drag_threshold = int(v),
                    _ => panic!("{t} has no field {name}"),
                }
            }
            Kind::EventSystem(system)
        }
        "SelectProbe" => {
            let mut probe = SelectProbe::default();
            for (name, v) in fields(c) {
                match name.as_str() {
                    "OnSelectDo" => probe.on_select = reentry(v),
                    "OnDeselectDo" => probe.on_deselect = reentry(v),
                    "Target" => probe.target = comp(v),
                    _ => panic!("{t} has no field {name}"),
                }
            }
            Kind::SelectProbe(probe)
        }
        _ => panic!("no component {t}"),
    }
}

fn handler(name: &str) -> Handler {
    match name {
        "pointerEnter" => Handler::PointerEnter,
        "pointerExit" => Handler::PointerExit,
        "pointerDown" => Handler::PointerDown,
        "pointerUp" => Handler::PointerUp,
        "pointerClick" => Handler::PointerClick,
        "initializePotentialDrag" => Handler::InitializePotentialDrag,
        "beginDrag" => Handler::BeginDrag,
        "drag" => Handler::Drag,
        "endDrag" => Handler::EndDrag,
        "scroll" => Handler::Scroll,
        "select" => Handler::Select,
        "deselect" => Handler::Deselect,
        "move" => Handler::Move,
        "submit" => Handler::Submit,
        "cancel" => Handler::Cancel,
        _ => panic!("no handler {name}"),
    }
}

pub fn button(v: &Value) -> InputButton {
    [InputButton::Left, InputButton::Right, InputButton::Middle][int(v) as usize]
}

/// `EventsOps.Data`
fn data(system: Option<CompId>, handler: Handler, arg: &Value) -> EventData {
    match handler {
        Handler::Select | Handler::Deselect | Handler::Submit | Handler::Cancel => return EventData::base(system),
        Handler::Move => {
            let dir = [MoveDirection::Left, MoveDirection::Up, MoveDirection::Right, MoveDirection::Down, MoveDirection::None][int(&arg[0]) as usize];
            return EventData::axis(system, dir, vec2(&arg[1]));
        }
        _ => {}
    }
    let mut pointer = PointerEventData::default();
    if arg.is_number() {
        pointer.button = button(arg);
        return EventData::pointer(system, pointer);
    }
    for (name, v) in arg.as_object().unwrap() {
        match name.as_str() {
            "b" => pointer.button = button(v),
            "pos" => pointer.position = vec2(v),
            "delta" => pointer.delta = vec2(v),
            "scroll" => pointer.scroll_delta = vec2(v),
            "display" => pointer.display_index = int(v),
            "press" => pointer.press_screen_position = vec2(v),
            "pressDisplay" => pointer.press_display_index = int(v),
            _ => panic!("event data {name}"),
        }
    }
    EventData::pointer(system, pointer)
}

fn found(c: Option<CompId>) -> Option<String> {
    Some(format!("f{}", c.map_or(-1, |c| c.node as i64)))
}

/// `EventsOps.Member`
fn member(ui: &mut Ui, c: CompId, member: &str, arg: &Value) -> Option<String> {
    let side = |name: &str| [MoveDirection::Left, MoveDirection::Right, MoveDirection::Up, MoveDirection::Down][["Left", "Right", "Up", "Down"].iter().position(|s| *s == name).unwrap()];
    match (&ui.nodes[c.node].components[c.index].kind, member) {
        (_, "Select") => ui.selectable_select(c),
        (_, "current") => ui.event_system_set_current(c),
        (_, "FindSelectable") => return found(ui.selectable_find_selectable(c, [float(&arg[0]), float(&arg[1]), float(&arg[2])])),
        (_, on) if on.starts_with("FindSelectableOn") => return found(ui.selectable_find_selectable_on(c, side(&on[16..]))),
        (_, "navigation") => ui.selectable_set_navigation(c, navigation(arg)),
        (Kind::CanvasGroup(_), "interactable") => ui.canvas_group_set_interactable(c, flag(arg)),
        (Kind::CanvasGroup(_), "ignoreParentGroups") => ui.canvas_group_set_ignore_parent_groups(c, flag(arg)),
        (_, "interactable") => ui.selectable_set_interactable(c, flag(arg)),
        _ => super::scroll::op(ui, c, member, arg),
    }
    None
}

/// The events since the last call, as `EventsOps` logs them.
fn drain(ui: &mut Ui, log: &mut Vec<String>) {
    log.extend(std::mem::take(&mut ui.events).into_iter().map(|e| match e {
        ValueChanged::Float(node, v) => format!("v{node}={}", hex(v)),
        ValueChanged::Bool(node, v) => format!("t{node}={}", u8::from(v)),
        ValueChanged::Vec2(node, v) => format!("r{node}={}{}", hex(v[0]), hex(v[1])),
        ValueChanged::Click(node) => format!("c{node}"),
        ValueChanged::Selected(node, selected, saw) => format!("{}{node}@{}", if selected { 's' } else { 'd' }, saw.map_or(-1, |n| n as i64)),
    }));
}

/// `EventsOps.Op`
fn op(ui: &mut Ui, log: &mut Vec<String>, o: &Value) {
    let (at, index, name, arg) = (o[0].as_i64().unwrap(), o[1].as_i64().unwrap(), o[2].as_str().unwrap(), &o[3]);
    let errors = ui.input.logged_errors;
    let system = ui.event_system_current();
    let result = if index >= 0 {
        member(ui, CompId { node: at as usize, index: index as usize }, name, arg)
    } else {
        let go = match at {
            -2 => system.and_then(|e| ui.event_system(e).current_selected_game_object()),
            -1 => None,
            _ => Some(at as usize),
        };
        if name == "select" {
            if let Some(system) = system {
                ui.event_system_set_selected_game_object(system, go);
            }
            None
        } else {
            let (hierarchy, name) = name.split_once(':').map(|(prefix, name)| (prefix == "up", name)).unwrap();
            // A move may name the EventSystem its data is made on.
            let on = arg.get(2).filter(|_| name == "move").map_or(system, |n| ui.nodes[int(n) as usize].components.iter().position(|c| matches!(c.kind, Kind::EventSystem(_))).map(|index| CompId { node: int(n) as usize, index }));
            let mut event_data = data(on, handler(name), arg);
            Some(if hierarchy {
                format!("u{}", ui.execute_hierarchy(go, &mut event_data, handler(name)).map_or(-1, |n| n as i64))
            } else {
                format!("x{}", u8::from(ui.execute(go, &mut event_data, handler(name))))
            })
        }
    };
    drain(ui, log);
    log.extend(result);
    log.extend((errors..ui.input.logged_errors).map(|_| "g".to_string()));
}

fn hex2(v: [f32; 2]) -> String {
    hex(v[0]) + &hex(v[1])
}

fn bits(flags: &[bool]) -> String {
    flags.iter().map(|&f| if f { '1' } else { '0' }).collect()
}

/// `EventsKind.State`
fn state(ui: &Ui, c: CompId) -> Option<String> {
    Some(match &ui.nodes[c.node].components[c.index].kind {
        Kind::Graphic(g) => g.renderer_color.into_iter().map(hex).collect(),
        Kind::EventSystem(e) => format!("{}{}", e.current_selected_game_object().map_or(-1, |n| n as i64), bits(&[e.already_selecting(), ui.event_system_current() == Some(c)])),
        kind if kind.is_selectable() => {
            let s = ui.selectable(c);
            let mut record = bits(&s.flags()) + &bits(&[s.is_interactable()]) + &(s.current_selection_state() as u8).to_string();
            match kind {
                Kind::Toggle(toggle) => record += &bits(&[toggle.is_on]),
                Kind::Slider(slider) => record += &(hex(slider.raw_value) + &hex2(slider.offset)),
                Kind::Scrollbar(bar) => record += &(hex(bar.raw_value) + &hex2(bar.drag.offset) + &hex(bar.drag.drag_start_size) + &bits(&[bar.drag.is_pointer_down_and_not_dragging, bar.drag.is_dragging])),
                _ => {}
            }
            record
        }
        Kind::ScrollRect(s) => {
            let (floats, flags) = s.snapshot();
            hex2(s.velocity) + &hex2(s.drag.pointer_start_local_cursor) + &hex2(s.drag.content_start_position) + &hex2([floats[14], floats[15]]) + &bits(&[s.drag.dragging, flags[3], flags[0]])
        }
        _ => return None,
    })
}

/// `EventsKind.Pass`
fn pass(ui: &mut Ui, log: &mut Vec<String>) -> Vec<String> {
    let mut record = super::pass(ui);
    for node in 0..ui.nodes.len() {
        record.extend((0..ui.nodes[node].components.len()).filter_map(|index| state(ui, CompId { node, index })));
    }
    record.push(ui.all_selectables().iter().map(|s| s.node.to_string()).collect::<Vec<_>>().join(","));
    drain(ui, log);
    record.push(std::mem::take(log).join(","));
    record
}

pub fn replay(scenario: &Value) -> (Vec<Vec<String>>, Ui) {
    let mut ui = Ui::new();
    let mut log = Vec::new();
    ui.unscaled_delta_time = float(&scenario["pre"]["dt"]);
    super::scroll::tune(&mut ui, &scenario["pre"]);
    build_into(&mut ui, scenario);
    let mut post = vec![pass(&mut ui, &mut log)];
    for step in scenario["steps"].as_array().unwrap() {
        ui.unscaled_delta_time = float(&step["dt"]);
        apply(&mut ui, step);
        drain(&mut ui, &mut log);
        for o in list(step, "ops") {
            op(&mut ui, &mut log, &o);
        }
        post.push(pass(&mut ui, &mut log));
    }
    (post, ui)
}

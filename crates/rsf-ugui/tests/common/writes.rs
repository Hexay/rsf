//! uioracle's `writes` scenarios (WritesGen / WritesKind): Rust.UI's style controls, judged by what they write.

use std::collections::HashMap;

use rsf_ugui::*;
use serde_json::Value;

use super::controls::hex;
use super::writes_build::{color, style, style_index};
use super::{apply, build_into, flag, float, int, list, node};

fn at(arg: &Value) -> PointerEventData {
    PointerEventData { position: super::vec2(&arg["pos"]), ..Default::default() }
}

/// `WritesKind.Op`
fn op(ui: &mut Ui, c: CompId, member: &str, arg: &Value) {
    let button = matches!(&ui.nodes[c.node].components[c.index].kind, Kind::RustControl(RustControl { control: Control::Button(_), .. }));
    let toggle = matches!(&ui.nodes[c.node].components[c.index].kind, Kind::RustControl(RustControl { control: Control::Toggle(_), .. }));
    match (&ui.nodes[c.node].components[c.index].kind, member) {
        (Kind::Graphic(_) | Kind::Text(_), "color") => ui.graphic_set_color(c, color(arg)),
        (Kind::Text(_), "Icon" | "SetIcon") => ui.rust_icon_set_icon(c, int(arg)),
        (Kind::RustStyler(_), "Styles") => ui.rust_styler_set_styles(c, style_index(arg)),
        (Kind::RustStyler(_), "Group") => ui.rust_styler_set_group(c, int(arg)),
        (Kind::RustControl(_), "IsDragging") => ui.rust_is_dragging = flag(arg),
        (Kind::RustControl(_), "OnPointerEnter") => ui.rust_control_on_pointer_inside(c, true),
        (Kind::RustControl(_), "OnPointerExit") => ui.rust_control_on_pointer_inside(c, false),
        (Kind::RustControl(_), "SetDisabled") => ui.rust_control_set_disabled(c, flag(arg)),
        (Kind::RustControl(_), "SetPressed") => ui.rust_control_set_pressed(c, flag(arg)),
        (Kind::RustControl(_), "Styles") => ui.rust_control_set_styles(c, style_index(arg)),
        (Kind::RustControl(_), "ApplyStyles") => ui.rust_control_apply_styles(c),
        (_, "OnPointerDown") if arg.is_object() => ui.rust_slider_on_pointer_down(c, &at(arg)),
        (_, "OnDrag") => ui.rust_slider_on_drag(c, &at(arg)),
        (_, "OnInitializePotentialDrag") => {}
        (_, "OnPointerDown") if button => ui.rust_button_on_pointer_down(c),
        (_, "OnPointerDown") if toggle => ui.rust_toggle_on_pointer_down(c),
        (_, "OnPointerUp") if button => {}
        (_, "OnPointerUp") => ui.rust_slider_on_pointer_up(c),
        (_, "OnPointerClick") => ui.rust_button_on_pointer_click(c, int(arg) == 0),
        (_, "Press") => ui.rust_button_press(c),
        (_, "UnPress") => ui.rust_button_un_press(c),
        (_, "SetToggleTrue") => ui.rust_button_toggle(c, true, false, flag(arg)),
        (_, "SetToggleTrueForced") => ui.rust_button_toggle(c, true, true, flag(arg)),
        (_, "SetToggleFalse") => ui.rust_button_toggle(c, false, false, flag(arg)),
        (_, "SetToggleVisualOff") => ui.rust_button_set_toggle_visual_off(c),
        (_, "SetToggleVisualOn") => ui.rust_button_set_toggle_visual_on(c),
        (_, "Toggle") => ui.rust_button_toggle(c, flag(&arg[0]), flag(&arg[1]), flag(&arg[2])),
        (_, "DoUnpressSiblings") => ui.rust_button_do_unpress_siblings(c),
        (_, "Value") if button => ui.rust_button_set_value(c, flag(arg)),
        (_, "Value" | "SliderChanged") => ui.rust_slider_set_value(c, float(arg)),
        (_, "ValueNormalized") => ui.rust_slider_set_value_normalized(c, float(arg)),
        (_, "SetMaxValue") => ui.rust_slider_set_max_value(c, float(arg)),
        (_, "SetValue") => ui.rust_toggle_set_value(c, flag(arg)),
        (_, other) => panic!("op {other}"),
    }
}

fn hexes(values: &[f32]) -> String {
    values.iter().copied().map(hex).collect()
}

/// `WritesKind`'s trace: the writes drained in order, then what a poll finds changed.
#[derive(Default)]
struct Trace {
    entries: Vec<String>,
    polled: HashMap<String, String>,
    /// Components each node declares: one added at run time has no enabled flag in the node record.
    declared: Vec<usize>,
}

impl Trace {
    fn drain(&mut self, ui: &mut Ui) {
        for write in ui.writes.as_mut().unwrap().drain(..) {
            self.entries.push(match write {
                Write::Active(n, v) => format!("n{n}:active={}", u8::from(v)),
                Write::AnchorMin(n, v) => format!("n{n}:anchorMin={}", hexes(&v)),
                Write::AnchorMax(n, v) => format!("n{n}:anchorMax={}", hexes(&v)),
                Write::SizeDelta(n, v) => format!("n{n}:sizeDelta={}", hexes(&v)),
                Write::TextColor(c, v) => format!("t{}.{}:color={}", c.node, c.index, hexes(&v)),
                Write::TextMargin(c, v) => format!("t{}.{}:margin={}", c.node, c.index, hexes(&v)),
                Write::TextValue(c, v) => format!("t{}.{}:text={}", c.node, c.index, v.encode_utf16().map(|unit| format!("{unit:x}")).collect::<Vec<_>>().join(".")),
                Write::Event(c, name, arg) => {
                    let arg = match arg {
                        EventArg::None => String::new(),
                        EventArg::Bool(v) => format!("={}", u8::from(v)),
                        EventArg::Float(v) => format!("={}", hex(v)),
                    };
                    format!("e{}.{}:{name}{arg}", c.node, c.index)
                }
            });
        }
    }

    fn changed(&mut self, id: String, value: String) {
        if self.polled.get(&id) != Some(&value) {
            self.entries.push(format!("{id}={value}"));
            self.polled.insert(id, value);
        }
    }

    /// `WritesKind.Poll`
    fn poll(&mut self, ui: &mut Ui) {
        self.drain(ui);
        for node in 0..ui.nodes.len() {
            let mut gradient = None;
            for (index, component) in ui.nodes[node].components.iter().enumerate() {
                match &component.kind {
                    Kind::Graphic(g) if index < self.declared[node] => {
                        self.changed(format!("g{node}.{index}:color"), hexes(&g.color));
                        self.changed(format!("g{node}.{index}:fill"), hex(g.fill_amount()));
                    }
                    Kind::UiGradient(g) if gradient.is_none() => {
                        gradient = Some(format!("{}{}{}{}{}", u8::from(component.enabled), g.direction, hexes(&g.color1), hexes(&g.color2), hex(g.offset)));
                    }
                    _ => {}
                }
            }
            if let Some(gradient) = gradient {
                self.changed(format!("u{node}"), gradient);
            }
        }
    }

    /// `WritesKind.Pass`
    fn pass(&mut self, ui: &mut Ui) -> Vec<String> {
        let mut record = super::pass(ui);
        for (node, r) in record.iter_mut().enumerate() {
            r.truncate(144 + self.declared[node]);
        }
        self.poll(ui);
        for node in 0..ui.nodes.len() {
            for component in &ui.nodes[node].components[..self.declared[node]] {
                match &component.kind {
                    Kind::RustControl(control) => record.push(match &control.control {
                        Control::Toggle(toggle) => format!("{}:{}", control.current_state, u8::from(toggle.value)),
                        Control::Slider(slider) => format!("{}:{}{}", control.current_state, hex(slider.value_internal), hex(slider.last_callback_value)),
                        _ => control.current_state.to_string(),
                    }),
                    Kind::Text(text) => record.push(hexes(&text.color) + &hexes(&text.margin)),
                    Kind::Graphic(g) => record.push(hexes(&g.color) + &hex(g.fill_amount())),
                    _ => {}
                }
            }
        }
        record.push(ui.nodes.iter().map(|n| if n.active_self { '1' } else { '0' }).collect());
        record.push(std::mem::take(&mut self.entries).join(","));
        record
    }
}

pub fn replay(scenario: &Value) -> (Vec<Vec<String>>, Ui) {
    let pre = &scenario["pre"];
    let mut ui = Ui::new();
    ui.styles = pre["styles"].as_array().unwrap().iter().map(style).collect();
    super::writes_tween::styles(&mut ui, &pre["styles"]);
    ui.unscaled_delta_time = float(&pre["dt"]);
    super::writes_tween::delta_time(&mut ui, pre);
    ui.writes = Some(Vec::new());
    build_into(&mut ui, scenario);
    let nodes = pre["nodes"].as_array().unwrap();
    for (id, n) in nodes.iter().enumerate() {
        ui.nodes[id].name = n.get("name").and_then(Value::as_str).unwrap_or_default().to_owned();
    }
    let mut trace = Trace { declared: nodes.iter().map(|n| n["c"].as_array().unwrap().len()).collect(), ..Trace::default() };
    trace.poll(&mut ui);
    let mut post = vec![trace.pass(&mut ui)];
    for step in scenario["steps"].as_array().unwrap() {
        ui.unscaled_delta_time = float(&step["dt"]);
        super::writes_tween::delta_time(&mut ui, step);
        apply(&mut ui, step);
        trace.poll(&mut ui);
        for o in list(step, "ops") {
            op(&mut ui, CompId { node: node(&o[0]), index: node(&o[1]) }, o[2].as_str().unwrap(), &o[3]);
            trace.poll(&mut ui);
        }
        post.push(trace.pass(&mut ui));
    }
    (post, ui)
}

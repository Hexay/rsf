//! The components of a `writes` scenario, by serialized field name.

use rsf_ugui::*;
use serde_json::Value;

use super::controls::{comp, rect};
use super::{fields, flag, float, int};

pub fn color(v: &Value) -> Color {
    ["r", "g", "b", "a"].map(|channel| float(&v[channel]))
}

fn vector4(v: &Value) -> [f32; 4] {
    ["x", "y", "z", "w"].map(|axis| float(&v[axis]))
}

pub fn style_index(v: &Value) -> Option<usize> {
    usize::try_from(v.as_i64().unwrap()).ok()
}

fn group(v: &Value, group: &mut StyleGroup) {
    for (name, v) in v.as_object().unwrap() {
        match name.as_str() {
            "UseGradient" => group.use_gradient = flag(v),
            "GradientDirection" => group.gradient_direction = int(v),
            "BgStart" => group.bg_start = color(v),
            "BgEnd" => group.bg_end = color(v),
            "BgOffset" => group.bg_offset = float(v),
            "Bg" => group.bg = color(v),
            "Fg" => group.fg = color(v),
            "Icon" => group.icon = color(v),
            "OverrideBg" | "OverrideFg" | "OverrideIcon" => {}
            _ => panic!("StyleAsset.Group has no field {name}"),
        }
    }
}

fn override_group(v: &Value) -> OverrideGroup {
    let mut o = OverrideGroup::default();
    group(v, &mut o.group);
    let set = |name: &str, default: bool| v.get(name).map_or(default, flag);
    (o.override_bg, o.override_fg, o.override_icon) = (set("OverrideBg", true), set("OverrideFg", true), set("OverrideIcon", true));
    o
}

pub fn style(v: &Value) -> StyleAsset {
    let mut normal = StyleGroup::default();
    group(&v["Normal"], &mut normal);
    StyleAsset { normal, hovered: override_group(&v["Hovered"]), pressed: override_group(&v["Pressed"]), disabled: override_group(&v["Disabled"]), ..StyleAsset::default() }
}

fn text(c: &Value, t: &str) -> Text {
    let mut text = Text { icon: (t == "RustIcon").then_some(0), ..Text::default() };
    (text.natural_width, text.line_height, text.normal_spacing_offset) = (float(&c["text"]["w"]), float(&c["text"]["h"]), float(&c["text"]["s"]));
    for (name, v) in fields(c) {
        match name.as_str() {
            "_icon" => text.icon = Some(int(v)),
            "AutoSetWidth" => text.auto_set_width = flag(v),
            "AutoSetHeight" => text.auto_set_height = flag(v),
            "AutoSizeParent" => text.auto_size_parent = flag(v),
            "MinWidth" => text.min_width = float(v),
            "MaxWidth" => text.max_width = float(v),
            "MinHeight" => text.min_height = float(v),
            "MaxHeight" => text.max_height = float(v),
            _ => panic!("{t} has no field {name}"),
        }
    }
    text
}

fn control(c: &Value, t: &str) -> RustControl {
    let (mut button, mut toggle, mut slider, mut wrapper_text) = (RustButton::default(), RustToggle::default(), RustSlider::default(), None);
    let mut control = RustControl::new(Control::Wrapper(None));
    for (name, v) in fields(c) {
        match (name.as_str(), t) {
            ("_styles", _) => control.styles = style_index(v),
            ("_useCustomStyle", _) => control.use_custom_style = flag(v),
            ("_embeddedNormal", _) => group(v, &mut control.embedded.normal),
            ("_embeddedHovered", _) => control.embedded.hovered = override_group(v),
            ("_embeddedPressed", _) => control.embedded.pressed = override_group(v),
            ("_embeddedDisabled", _) => control.embedded.disabled = override_group(v),
            ("CurrentState", _) => control.current_state = int(v),
            ("Background", "RustButton") => button.background = comp(v),
            ("Text", "RustButton") => button.text = comp(v),
            ("SubText", "RustButton") => button.sub_text = comp(v),
            ("Icon", "RustButton") => button.icon = comp(v),
            ("IconImage", "RustButton") => button.icon_image = comp(v),
            ("IsToggle", "RustButton") => button.is_toggle = flag(v),
            ("UnpressSiblings", "RustButton") => button.unpress_siblings = flag(v),
            ("PreventToggleOff", "RustButton") => button.prevent_toggle_off = flag(v),
            ("TabPanelTarget", "RustButton") => button.tab_panel_target = rect(v),
            ("TextMargin", "RustButton") => button.text_margin = vector4(v),
            ("TextMarginNoIcon", "RustButton") => button.text_margin_no_icon = vector4(v),
            ("StyleOff", "RustToggle") => toggle.style_off = style_index(v),
            ("Handle", "RustToggle") => toggle.handle = comp(v),
            ("TextOn", "RustToggle") => toggle.text_on = comp(v),
            ("TextOff", "RustToggle") => toggle.text_off = comp(v),
            ("TextAlphaWhenDisabled", "RustToggle") => toggle.text_alpha_when_disabled = float(v),
            ("Value", "RustToggle") => toggle.value = flag(v),
            ("SliderWidth", "RustToggle") => toggle.slider_width = float(v),
            ("SliderCanvas", "RustSlider") => slider.slider_canvas = comp(v),
            ("MinValue", "RustSlider") => slider.min_value = float(v),
            ("MaxValue", "RustSlider") => slider.max_value = float(v),
            ("Integer", "RustSlider") => slider.integer = flag(v),
            ("ValueInternal", "RustSlider") => slider.value_internal = float(v),
            ("Text", "RustWrapper") => wrapper_text = comp(v),
            _ => panic!("{t} has no field {name}"),
        }
    }
    control.control = match t {
        "RustButton" => Control::Button(button),
        "RustToggle" => Control::Toggle(toggle),
        "RustSlider" => Control::Slider(slider),
        _ => Control::Wrapper(wrapper_text),
    };
    control
}

pub fn kind(c: &Value, t: &str) -> Kind {
    match t {
        "Image" => {
            let mut image = Graphic::default();
            let mut source = Image::default();
            for (name, v) in fields(c) {
                match name.as_str() {
                    "m_Color" => image.color = color(v),
                    "m_Type" => source.image_type = super::mesh::image_type(v),
                    "m_FillAmount" => source.fill_amount = super::float(v),
                    _ => panic!("{t} has no field {name}"),
                }
            }
            image.source = GraphicSource::Image(source);
            Kind::Graphic(image)
        }
        "RustText" | "RustIcon" => Kind::Text(text(c, t)),
        "UIGradient" => {
            let mut gradient = UiGradient::default();
            for (name, v) in fields(c) {
                match name.as_str() {
                    "m_Color1" => gradient.color1 = color(v),
                    "m_Color2" => gradient.color2 = color(v),
                    "m_Offset1" => gradient.offset = float(v),
                    "m_Direction" => gradient.direction = int(v),
                    _ => panic!("{t} has no field {name}"),
                }
            }
            Kind::UiGradient(gradient)
        }
        "RustStyler" => {
            let comps = |v: &Value| v.as_array().unwrap().iter().map(comp).collect();
            let mut styler = RustStyler::default();
            for (name, v) in fields(c) {
                match name.as_str() {
                    "_styles" => styler.styles = style_index(v),
                    "_group" => styler.group = int(v),
                    "Foreground" => styler.foreground = comps(v),
                    "Background" => styler.background = comps(v),
                    "Icon" => styler.icon = comps(v),
                    _ => panic!("{t} has no field {name}"),
                }
            }
            Kind::RustStyler(styler)
        }
        _ => Kind::RustControl(control(c, t)),
    }
}


//! Rust.UI's components, StyleAssets and Coffee's UIGradient from their serialized fields.

use rsf_ugui::*;
use serde_json::{Map, Value as Json};

use crate::assets::Tables;
use crate::fields::{Classes, Fields, set};
use crate::kinds::GRAPHICS;
use crate::model::TextShim;

const IMAGE: &[&str] = &["Image"];
const TEXT: &[&str] = &["RustText"];

fn style_group(f: &mut Fields<'_>, group: &mut StyleGroup) {
    set(&mut group.use_gradient, f.flag("UseGradient"));
    set(&mut group.gradient_direction, f.int("GradientDirection"));
    set(&mut group.bg_start, f.color("BgStart"));
    set(&mut group.bg_end, f.color("BgEnd"));
    set(&mut group.bg_offset, f.float("BgOffset"));
    set(&mut group.bg, f.color("Bg"));
    set(&mut group.fg, f.color("Fg"));
    set(&mut group.icon, f.color("Icon"));
}

fn override_group(f: &mut Fields<'_>) -> OverrideGroup {
    let mut o = OverrideGroup::default();
    style_group(f, &mut o.group);
    (o.override_bg, o.override_fg, o.override_icon) = (true, true, true);
    set(&mut o.override_bg, f.flag("OverrideBg"));
    set(&mut o.override_fg, f.flag("OverrideFg"));
    set(&mut o.override_icon, f.flag("OverrideIcon"));
    o
}

/// A StyleAsset; `json` is left with the fields read.
pub fn style(json: &mut Json) -> StyleAsset {
    let mut empty = Map::new();
    let mut f = Fields::new(json.as_object_mut().unwrap_or(&mut empty), &[]);
    let mut asset = StyleAsset::default();
    set(&mut asset.tween, f.flag("Tween"));
    // TODO: `Curve` (the animation-curve ease) stays unread.
    f.nested("Transition", |f| {
        set(&mut asset.transition.duration, f.float("Duration"));
        set(&mut asset.transition.ease, f.int("Ease"));
    });
    f.nested("Normal", |f| style_group(f, &mut asset.normal));
    set(&mut asset.hovered, f.nested("Hovered", override_group));
    set(&mut asset.pressed, f.nested("Pressed", override_group));
    set(&mut asset.disabled, f.nested("Disabled", override_group));
    f.finish();
    asset
}

fn style_index(f: &mut Fields<'_>, name: &str) -> Option<Option<usize>> {
    f.int(name).map(|i| usize::try_from(i).ok())
}

/// The stand-in measure of a text: half an em per character, a 1.25 em line (ours on both sides, not TMP's).
pub fn text_shim(fields: &Map<String, Json>) -> TextShim {
    let size = fields.get("m_fontSize").and_then(crate::value::float_of).unwrap_or(0.0);
    let chars = fields.get("m_text").and_then(Json::as_str).map_or(0, |s| s.chars().count());
    TextShim { width: chars as f32 * size * 0.5, line_height: size * 1.25, spacing: 0.0 }
}

fn text(f: &mut Fields<'_>, class: &str, shim: TextShim) -> Text {
    let mut text = Text { icon: (class == "RustIcon").then_some(0), natural_width: shim.width, line_height: shim.line_height, normal_spacing_offset: shim.spacing, ..Text::default() };
    if class == "RustIcon" {
        set(&mut text.icon, f.int("_icon").map(Some));
    }
    set(&mut text.margin, f.floats("m_margin", ["x", "y", "z", "w"]));
    set(&mut text.auto_set_width, f.flag("AutoSetWidth"));
    set(&mut text.auto_set_height, f.flag("AutoSetHeight"));
    set(&mut text.auto_size_parent, f.flag("AutoSizeParent"));
    set(&mut text.min_width, f.float("MinWidth"));
    set(&mut text.max_width, f.float("MaxWidth"));
    set(&mut text.min_height, f.float("MinHeight"));
    set(&mut text.max_height, f.float("MaxHeight"));
    text
}

fn control(f: &mut Fields<'_>, class: &str) -> RustControl {
    let mut control = RustControl::new(Control::Wrapper(None));
    set(&mut control.styles, style_index(f, "_styles"));
    set(&mut control.use_custom_style, f.flag("_useCustomStyle"));
    f.nested("_embeddedNormal", |f| style_group(f, &mut control.embedded.normal));
    set(&mut control.embedded.hovered, f.nested("_embeddedHovered", override_group));
    set(&mut control.embedded.pressed, f.nested("_embeddedPressed", override_group));
    set(&mut control.embedded.disabled, f.nested("_embeddedDisabled", override_group));
    set(&mut control.current_state, f.int("CurrentState"));
    control.control = match class {
        "RustButton" => {
            let mut button = RustButton::default();
            set(&mut button.background, f.comp("Background", IMAGE));
            set(&mut button.text, f.comp("Text", TEXT));
            set(&mut button.sub_text, f.comp("SubText", TEXT));
            set(&mut button.icon, f.comp("Icon", &["RustIcon"]));
            set(&mut button.icon_image, f.comp("IconImage", IMAGE));
            set(&mut button.is_toggle, f.flag("IsToggle"));
            set(&mut button.unpress_siblings, f.flag("UnpressSiblings"));
            set(&mut button.prevent_toggle_off, f.flag("PreventToggleOff"));
            set(&mut button.tab_panel_target, f.rect("TabPanelTarget"));
            set(&mut button.text_margin, f.floats("TextMargin", ["x", "y", "z", "w"]));
            set(&mut button.text_margin_no_icon, f.floats("TextMarginNoIcon", ["x", "y", "z", "w"]));
            Control::Button(button)
        }
        "RustToggle" => {
            let mut toggle = RustToggle::default();
            set(&mut toggle.style_off, style_index(f, "StyleOff"));
            set(&mut toggle.handle, f.comp("Handle", IMAGE));
            set(&mut toggle.text_on, f.comp("TextOn", TEXT));
            set(&mut toggle.text_off, f.comp("TextOff", TEXT));
            set(&mut toggle.text_alpha_when_disabled, f.float("TextAlphaWhenDisabled"));
            set(&mut toggle.value, f.flag("Value"));
            set(&mut toggle.slider_width, f.float("SliderWidth"));
            Control::Toggle(toggle)
        }
        "RustSlider" => {
            let mut slider = RustSlider::default();
            set(&mut slider.slider_canvas, f.comp("SliderCanvas", IMAGE));
            set(&mut slider.min_value, f.float("MinValue"));
            set(&mut slider.max_value, f.float("MaxValue"));
            set(&mut slider.integer, f.flag("Integer"));
            set(&mut slider.value_internal, f.float("ValueInternal"));
            Control::Slider(slider)
        }
        _ => Control::Wrapper(f.comp("Text", TEXT).flatten()),
    };
    control
}

/// The `Kind` of a Rust.UI class or UIGradient; `None` = not one of them.
pub fn kind(class: &str, f: &mut Fields<'_>, shim: Option<TextShim>) -> Option<Kind> {
    Some(match class {
        "RustLayout" => {
            let mut l = RustLayout::default();
            set(&mut l.mode, f.pick("Mode", &[LayoutMode::Top, LayoutMode::Left, LayoutMode::Right, LayoutMode::Bottom]));
            set(&mut l.reverse_order, f.flag("ReverseOrder"));
            set(&mut l.spacing, f.float("Spacing"));
            set(&mut l.padding, f.offset("Padding").map(|v| RectOffset { left: v[0], right: v[1], top: v[2], bottom: v[3] }));
            set(&mut l.children_fill, f.flag("ChildrenFill"));
            set(&mut l.resize_to_children, f.flag("ResizeToChildren"));
            set(&mut l.resize_to_children_opposite, f.flag("ResizeToChildrenOpposite"));
            set(&mut l.ignore_layout, f.rects("IgnoreLayout", false).map(|list| list.into_iter().flatten().collect()));
            set(&mut l.max_height, f.int("MaxHeight"));
            Kind::RustLayout(l)
        }
        "RustLayoutOrder" => {
            let mut o = RustLayoutOrder::default();
            set(&mut o.order, f.rects("Order", true));
            Kind::RustLayoutOrder(o)
        }
        "RustText" | "RustIcon" => Kind::Text(text(f, class, shim.unwrap_or(TextShim { width: 0.0, line_height: 0.0, spacing: 0.0 }))),
        "UIGradient" => {
            let mut gradient = UiGradient::default();
            set(&mut gradient.color1, f.color("m_Color1"));
            set(&mut gradient.color2, f.color("m_Color2"));
            set(&mut gradient.offset, f.float("m_Offset1"));
            set(&mut gradient.direction, f.int("m_Direction"));
            Kind::UiGradient(gradient)
        }
        "RustStyler" => {
            let mut styler = RustStyler::default();
            set(&mut styler.styles, style_index(f, "_styles"));
            set(&mut styler.group, f.int("_group"));
            set(&mut styler.foreground, f.comps("Foreground", GRAPHICS));
            set(&mut styler.background, f.comps("Background", GRAPHICS));
            set(&mut styler.icon, f.comps("Icon", GRAPHICS));
            Kind::RustStyler(styler)
        }
        "RustButton" | "RustToggle" | "RustSlider" | "RustWrapper" => Kind::RustControl(control(f, class)),
        _ => return None,
    })
}

/// Per node, the class of each `Port::Ui` slot.
pub fn classes(prefab: &crate::model::Prefab) -> Vec<Vec<String>> {
    prefab.nodes.iter().map(|n| n.slots().map(|c| c.class.clone()).collect()).collect()
}

/// A `Port::Ui` component built from its fields, which are left as the port read them.
pub fn build(class: &str, fields: &mut Map<String, Json>, shim: Option<TextShim>, classes: &Classes, tables: &Tables) -> Option<Kind> {
    let mut f = Fields::new(fields, classes).with_tables(tables);
    let kind = crate::kinds::kind(class, &mut f).or_else(|| kind(class, &mut f, shim));
    f.finish();
    kind
}

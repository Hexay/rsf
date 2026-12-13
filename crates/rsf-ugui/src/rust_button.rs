//! Rust.UI's RustButton: press / toggle logic, sibling unpress, tab panels, and the style it writes onto its
//! background (flat or UIGradient), texts and icons; a tweening style: rust_button_tween.rs.

use crate::graphic::color_lerp;
use crate::rust_control::{Control, HOVERED, PRESSED};
use crate::rust_style::StyleColorSet;
use crate::rust_text::vector4_eq;
use crate::tree::{CompId, Component, Kind, NodeId, Ui};
use crate::ui_gradient::UiGradient;
use crate::utility::Property;
use crate::writes::EventArg;

#[derive(Clone, Debug, Default)]
pub struct RustButton {
    pub background: Option<CompId>,
    pub text: Option<CompId>,
    pub sub_text: Option<CompId>,
    pub icon: Option<CompId>,
    pub icon_image: Option<CompId>,
    pub is_toggle: bool,
    pub unpress_siblings: bool,
    pub prevent_toggle_off: bool,
    pub tab_panel_target: Option<NodeId>,
    pub text_margin: [f32; 4],
    pub text_margin_no_icon: [f32; 4],
    /// `_gradient`, cached by the `gradient` getter.
    pub(crate) gradient: Option<CompId>,
    /// `_pendingTweenIds`: the colour tweens the last ApplyStyle started (rust_button_tween.rs).
    pub(crate) pending_tween_ids: Vec<i32>,
}

impl Ui {
    pub fn rust_button(&self, c: CompId) -> &RustButton {
        match &self.rust_control(c).control {
            Control::Button(button) => button,
            _ => panic!("not a RustButton"),
        }
    }

    pub(crate) fn rust_button_mut(&mut self, c: CompId) -> &mut RustButton {
        match &mut self.rust_control_mut(c).control {
            Control::Button(button) => button,
            _ => panic!("not a RustButton"),
        }
    }

    /// port: RustButton.set_Value
    pub fn rust_button_set_value(&mut self, c: CompId, value: bool) {
        if value != self.rust_control(c).is_pressed() {
            self.rust_control_set_flag(c, PRESSED, value);
            self.rust_control_apply_styles(c);
        }
    }

    /// port: RustButton.Press
    pub fn rust_button_press(&mut self, c: CompId) {
        if self.rust_control(c).is_disabled() {
            return;
        }
        let value = self.rust_control(c).is_pressed();
        if self.rust_button(c).is_toggle {
            if !self.rust_button(c).prevent_toggle_off || !value {
                self.rust_button_toggle(c, !value, false, true);
            }
        } else {
            self.rust_button_toggle(c, true, true, true);
        }
    }

    /// port: RustButton.UnPress
    pub fn rust_button_un_press(&mut self, c: CompId) {
        if self.rust_control(c).is_disabled() {
            return;
        }
        let value = self.rust_control(c).is_pressed();
        if self.rust_button(c).is_toggle {
            if self.rust_button(c).prevent_toggle_off && value {
                return;
            }
            self.rust_button_toggle(c, !value, false, true);
        } else {
            self.rust_button_toggle(c, false, true, true);
        }
        self.rust_control_apply_styles(c);
    }

    /// port: RustButton.OnPointerDown
    pub fn rust_button_on_pointer_down(&mut self, c: CompId) {
        if !self.rust_button(c).is_toggle {
            self.rust_button_press(c);
        }
    }

    /// port: RustButton.OnPointerClick — `left`: the event's button is the left one.
    pub fn rust_button_on_pointer_click(&mut self, c: CompId, left: bool) {
        if left {
            if self.rust_button(c).is_toggle {
                self.rust_button_press(c);
            } else {
                self.rust_button_un_press(c);
            }
        }
    }

    /// port: RustButton.OnPointerEnter
    /// port: RustButton.OnPointerExit
    pub(crate) fn rust_button_on_pointer_inside(&mut self, c: CompId, inside: bool) {
        self.rust_control_set_flag(c, HOVERED, inside);
        self.rust_control_apply_styles(c);
        if inside {
            return self.raise(c, "OnHovered", EventArg::None);
        }
        self.raise(c, "OnHoverEnd", EventArg::None);
        if !self.rust_button(c).is_toggle {
            self.rust_control_set_flag(c, PRESSED, false);
            self.rust_control_apply_styles(c);
        }
    }

    /// port: RustButton.SetToggleVisualOff
    pub fn rust_button_set_toggle_visual_off(&mut self, c: CompId) {
        if self.rust_control(c).is_pressed() {
            self.rust_control_set_flag(c, PRESSED, false);
            self.rust_control_apply_styles(c);
            self.rust_button_set_value(c, false);
        }
    }

    /// port: RustButton.SetToggleVisualOn
    pub fn rust_button_set_toggle_visual_on(&mut self, c: CompId) {
        if !self.rust_control(c).is_pressed() {
            // gotcha: the original masks with `&=`, clearing every flag; `Value = true` then sets Pressed.
            self.rust_control_mut(c).current_state &= PRESSED;
            self.rust_control_apply_styles(c);
            self.rust_button_set_value(c, true);
        }
    }

    /// port: RustButton.Toggle
    /// port: RustButton.SetToggleTrue
    /// port: RustButton.SetToggleTrueForced
    /// port: RustButton.SetToggleFalse
    pub fn rust_button_toggle(&mut self, c: CompId, value: bool, forced: bool, fire_events: bool) {
        if value {
            if self.rust_button(c).unpress_siblings {
                self.rust_button_do_unpress_siblings(c);
            }
            if self.rust_control(c).is_pressed() && !forced {
                return;
            }
            self.rust_control_set_flag(c, PRESSED, true);
            if fire_events {
                self.raise(c, "OnPressed", EventArg::None);
                self.raise(c, "OnToggleEnabled", EventArg::None);
                self.raise(c, "OnToggleChanged", EventArg::Bool(true));
            }
            self.rust_button_toggle_tab_panel(c, true);
        } else {
            if !self.rust_control(c).is_pressed() && !forced {
                return;
            }
            self.rust_control_set_flag(c, PRESSED, false);
            if fire_events {
                self.raise(c, "OnReleased", EventArg::None);
                self.raise(c, "OnToggleDisabled", EventArg::None);
                self.raise(c, "OnToggleChanged", EventArg::Bool(false));
            }
            self.rust_button_toggle_tab_panel(c, false);
        }
        self.rust_control_apply_styles(c);
    }

    /// port: RustButton.ToggleTabPanel — `Transform.Find` as the native model has it: a direct child by name.
    fn rust_button_toggle_tab_panel(&mut self, c: CompId, on_off: bool) {
        let Some(target) = self.rust_button(c).tab_panel_target else { return };
        let transform = self.nodes[target].children.iter().copied().find(|&child| self.nodes[child].name == self.nodes[c.node].name);
        if let Some(transform) = transform {
            self.set_active(transform, on_off);
        }
    }

    /// port: RustButton.DoUnpressSiblings — the original throws on a root object.
    pub fn rust_button_do_unpress_siblings(&mut self, c: CompId) {
        let Some(parent) = self.nodes[c.node].parent else { return };
        let mut index = 0;
        while let Some(&item) = self.nodes[parent].children.get(index) {
            index += 1;
            if item == c.node {
                continue;
            }
            let component = self.components_where(item, |k| matches!(k, Kind::RustControl(control) if matches!(control.control, Control::Button(_)))).first().copied();
            if let Some(component) = component {
                self.rust_button_toggle(component, false, false, true);
            }
        }
    }

    /// port: RustButton.OnDisable
    pub(crate) fn rust_button_on_disable(&mut self, c: CompId) {
        let is_toggle = self.rust_button(c).is_toggle;
        if !is_toggle && self.rust_control(c).is_pressed() {
            self.rust_control_set_flag(c, PRESSED, false);
            self.rust_control_apply_styles(c);
        }
        if !is_toggle && self.rust_control(c).is_hovered() {
            self.rust_control_set_flag(c, HOVERED, false);
            self.rust_control_apply_styles(c);
        }
    }

    /// port: RustButton.get_gradient
    fn rust_button_gradient(&mut self, c: CompId, background: CompId) -> Option<CompId> {
        if self.rust_button(c).gradient.is_none() {
            self.rust_button_mut(c).gradient = self.components_where(background.node, |k| matches!(k, Kind::UiGradient(_))).first().copied();
        }
        self.rust_button(c).gradient
    }

    /// port: RustButton.ApplyStyle
    pub(crate) fn rust_button_apply_style(&mut self, c: CompId, style: &StyleColorSet) {
        let transition = self.rust_button_cancel_pending_tweens(c);
        let button = self.rust_button(c).clone();
        if let Some(background) = button.background {
            if style.use_gradient {
                let gradient = match self.rust_button_gradient(c, background) {
                    Some(gradient) => gradient,
                    None => {
                        let added = self.add_component(background.node, Component::new(Kind::UiGradient(UiGradient::default())));
                        self.rust_button_mut(c).gradient = Some(added);
                        added
                    }
                };
                self.set_enabled(gradient, true);
                self.ui_gradient_set_direction(gradient, style.gradient_direction);
                self.rust_button_set_gradient_colors(gradient, style, transition);
                self.ui_gradient_set_offset(gradient, style.bg_offset);
                self.graphic_set_color(background, [1.0; 4]);
            } else {
                let gradient = self.rust_button_gradient(c, background);
                let from = match gradient.filter(|&gradient| self.comp(gradient).enabled) {
                    Some(gradient) => self.ui_gradient(gradient).color1,
                    None => self.graphic_color(background),
                };
                if let Some(gradient) = gradient {
                    self.set_enabled(gradient, false);
                }
                self.rust_button_set_color(c, background, from, style.bg, transition);
            }
        }
        if let Some(text) = button.text {
            self.rust_button_set_color(c, text, self.graphic_color(text), style.fg, transition);
        }
        if let Some(sub_text) = button.sub_text {
            self.rust_button_set_color(c, sub_text, self.graphic_color(sub_text), color_lerp(style.bg, style.fg, 0.5), transition);
        }
        if let Some(icon) = button.icon {
            self.rust_button_set_color(c, icon, self.graphic_color(icon), style.icon, transition);
        }
        if let Some(icon_image) = button.icon_image {
            self.rust_button_set_color(c, icon_image, self.graphic_color(icon_image), style.icon, transition);
        }
        let Some(text) = button.text else { return };
        let no_icon = button.icon.is_none_or(|icon| self.text(icon).icon == Some(0)) && button.icon_image.is_none();
        let vector = if no_icon { button.text_margin_no_icon } else { button.text_margin };
        if !vector4_eq(self.text(text).margin, vector) {
            self.text_set_margin(text, vector);
            self.rust_text_do_auto_size(text);
        }
        if let Some(sub_text) = button.sub_text
            && !vector4_eq(self.text(sub_text).margin, vector)
        {
            self.text_set_margin(sub_text, vector);
            self.rust_text_do_auto_size(sub_text);
        }
    }

    /// port: RustButton.get_minWidth
    /// port: RustButton.get_preferredWidth
    /// port: RustButton.get_flexibleWidth
    /// port: RustButton.get_minHeight
    /// port: RustButton.get_preferredHeight
    /// port: RustButton.get_flexibleHeight
    pub(crate) fn rust_button_layout_property(&self, c: CompId, property: Property) -> f32 {
        let Some(text) = self.rust_button(c).text else { return 0.0 };
        match property {
            Property::MinWidth | Property::PreferredWidth | Property::FlexibleWidth => self.rect(text.node).width,
            // The stand-in's TMP_Text values (tools/uioracle/shim).
            Property::MinHeight => 0.0,
            Property::PreferredHeight => self.text(text).line_height,
            Property::FlexibleHeight => -1.0,
        }
    }
}

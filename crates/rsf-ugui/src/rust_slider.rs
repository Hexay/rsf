//! Rust.UI's RustSlider: the clamped value, the fill it shows and its style.
//! TODO: pointer drags (ScreenPointToLocalPointInRectangle) wait on the `events` kind; `NumberInput` (TMP_InputField) is not ported.

use rsf_unity::mathf;

use crate::rust_control::{Control, PRESSED};
use crate::rust_style::StyleColorSet;
use crate::tree::{CompId, Ui};
use crate::utility::{inverse_lerp, round};
use crate::writes::EventArg;

#[derive(Clone, Debug, Default)]
pub struct RustSlider {
    pub slider_canvas: Option<CompId>,
    pub min_value: f32,
    pub max_value: f32,
    pub integer: bool,
    pub value_internal: f32,
    pub last_callback_value: f32,
}

impl Ui {
    pub fn rust_slider(&self, c: CompId) -> &RustSlider {
        match &self.rust_control(c).control {
            Control::Slider(slider) => slider,
            _ => panic!("not a RustSlider"),
        }
    }

    pub fn rust_slider_mut(&mut self, c: CompId) -> &mut RustSlider {
        match &mut self.rust_control_mut(c).control {
            Control::Slider(slider) => slider,
            _ => panic!("not a RustSlider"),
        }
    }

    /// port: RustSlider.get_ValueNormalized
    fn rust_slider_value_normalized(&self, c: CompId) -> f32 {
        let slider = self.rust_slider(c);
        inverse_lerp(slider.min_value, slider.max_value, slider.value_internal)
    }

    /// `SliderCanvas.fillAmount = ValueNormalized`; false where the original throws on a missing SliderCanvas.
    fn rust_slider_show(&mut self, c: CompId) -> bool {
        let Some(slider_canvas) = self.rust_slider(c).slider_canvas else {
            self.logged_exceptions += 1;
            return false;
        };
        let value_normalized = self.rust_slider_value_normalized(c);
        self.image_set_fill_amount(slider_canvas, value_normalized);
        true
    }

    /// port: RustSlider.set_Value
    /// port: RustSlider.SliderChanged
    pub fn rust_slider_set_value(&mut self, c: CompId, mut value: f32) {
        let slider = self.rust_slider(c).clone();
        value = mathf::clamp(value, slider.min_value, slider.max_value);
        if slider.integer {
            value = round(value);
        }
        if slider.value_internal != value {
            self.rust_slider_mut(c).value_internal = value;
        }
        if !self.rust_slider_show(c) {
            return;
        }
        if slider.last_callback_value != value {
            self.rust_slider_mut(c).last_callback_value = value;
            self.raise(c, "OnChanged", EventArg::Float(value));
        }
    }

    /// port: RustSlider.set_ValueNormalized
    pub fn rust_slider_set_value_normalized(&mut self, c: CompId, value: f32) {
        let slider = self.rust_slider(c);
        self.rust_slider_set_value(c, slider.min_value + (slider.max_value - slider.min_value) * value);
    }

    /// port: RustSlider.SetMaxValue
    pub fn rust_slider_set_max_value(&mut self, c: CompId, max: f32) {
        self.rust_slider_mut(c).max_value = max;
        self.rust_slider_show(c);
    }

    /// port: RustSlider.ApplyStyle
    pub(crate) fn rust_slider_apply_style(&mut self, c: CompId, style: &StyleColorSet) {
        let Some(slider_canvas) = self.rust_slider(c).slider_canvas else {
            self.logged_exceptions += 1;
            return;
        };
        self.graphic_set_color(slider_canvas, style.fg);
        if let Some(component) = self.image_on(c.node) {
            self.graphic_set_color(component, style.bg);
        }
    }

    /// port: RustSlider.OnPointerUp
    pub fn rust_slider_on_pointer_up(&mut self, c: CompId) {
        if !self.rust_control(c).is_disabled() {
            self.rust_control_set_flag(c, PRESSED, false);
            self.rust_is_dragging = false;
            self.rust_control_apply_styles(c);
        }
    }
}

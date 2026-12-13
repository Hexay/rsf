//! Rust.UI controls under the pointer: RustSlider's press and drag, and which handler ExecuteEvents reaches on
//! each control. TODO: RustSlider.NumberInput, RustInput (TMP_InputField: rsf-tmp), RustOption.

use crate::execute_events::{Handler, InputButton, PointerEventData};
use crate::rust_control::{Control, PRESSED};
use crate::tree::{CompId, Ui, Vec2};

impl Ui {
    /// False where the original throws on a missing SliderCanvas.
    /// port: RustSlider.UpdateDrag
    fn rust_slider_update_drag(&mut self, c: CompId, pos: Vec2) -> bool {
        let Some(slider_canvas) = self.rust_slider(c).slider_canvas else {
            self.logged_exceptions += 1;
            return false;
        };
        if let Some(local_point) = self.screen_point_to_local_point_in_rectangle(slider_canvas.node, pos) {
            let rect = self.rect(slider_canvas.node);
            self.rust_slider_set_value_normalized(c, (local_point[0] - rect.x) / rect.width);
        }
        true
    }

    /// port: RustSlider.OnPointerDown
    pub fn rust_slider_on_pointer_down(&mut self, c: CompId, event_data: &PointerEventData) {
        if !self.rust_control(c).is_disabled() && self.rust_slider_update_drag(c, event_data.position) {
            self.rust_control_set_flag(c, PRESSED, true);
            self.rust_is_dragging = true;
            self.rust_control_apply_styles(c);
        }
    }

    /// port: RustSlider.OnDrag
    pub fn rust_slider_on_drag(&mut self, c: CompId, event_data: &PointerEventData) {
        if !self.rust_control(c).is_disabled() {
            self.rust_slider_update_drag(c, event_data.position);
        }
    }

    /// The handler's interface method on a Rust.UI control (`Kind::implements` holds the interface lists).
    /// port: RustSlider.OnInitializePotentialDrag
    /// port: RustButton.OnPointerUp
    pub(crate) fn rust_control_dispatch(&mut self, c: CompId, event_data: &mut PointerEventData, handler: Handler) {
        use Handler::*;
        match (&self.rust_control(c).control, handler) {
            (_, PointerEnter) => self.rust_control_on_pointer_inside(c, true),
            (_, PointerExit) => self.rust_control_on_pointer_inside(c, false),
            (Control::Button(_), PointerDown) => self.rust_button_on_pointer_down(c),
            (Control::Button(_), PointerClick) => self.rust_button_on_pointer_click(c, event_data.button == InputButton::Left),
            (Control::Toggle(_), PointerDown) => self.rust_toggle_on_pointer_down(c),
            (Control::Slider(_), PointerDown) => self.rust_slider_on_pointer_down(c, event_data),
            (Control::Slider(_), PointerUp) => self.rust_slider_on_pointer_up(c),
            (Control::Slider(_), Drag) => self.rust_slider_on_drag(c, event_data),
            (Control::Slider(_), InitializePotentialDrag) => event_data.use_drag_threshold = false,
            _ => {}
        }
    }
}

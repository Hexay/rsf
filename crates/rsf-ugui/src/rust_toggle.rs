//! Rust.UI's RustToggle: an on / off switch whose handle slides and whose colours blend over 0.15 s in a coroutine.
//! Where the original dereferences a missing reference (it throws, and Unity logs it), these stop and count it in
//! `logged_exceptions`.

use crate::graphic::{Color, color_lerp};
use crate::rust_control::Control;
use crate::tree::{CompId, Routine, Ui, Vec2};
use crate::utility::lerp;
use crate::writes::EventArg;

#[derive(Clone, Debug)]
pub struct RustToggle {
    pub style_off: Option<usize>,
    pub handle: Option<CompId>,
    pub text_on: Option<CompId>,
    pub text_off: Option<CompId>,
    pub text_alpha_when_disabled: f32,
    pub value: bool,
    pub slider_width: f32,
    /// `anim`: the AnimateTo coroutine; it stays set when its object is deactivated under it.
    pub(crate) anim: Option<u64>,
}

impl Default for RustToggle {
    fn default() -> Self {
        Self { style_off: None, handle: None, text_on: None, text_off: None, text_alpha_when_disabled: 0.0, value: false, slider_width: 0.3, anim: None }
    }
}

/// The locals of `RustToggle.AnimateTo` that live across its yields.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ToggleAnimation {
    handle_min: Vec2,
    handle_max: Vec2,
    time: f32,
    bg: Option<CompId>,
}

const ANIM_TIME: f32 = 0.15;

/// port: ColorEx.WithAlpha
fn with_alpha(color: Color, a: f32) -> Color {
    [color[0], color[1], color[2], a]
}

impl Ui {
    pub fn rust_toggle(&self, c: CompId) -> &RustToggle {
        match &self.rust_control(c).control {
            Control::Toggle(toggle) => toggle,
            _ => panic!("not a RustToggle"),
        }
    }

    fn rust_toggle_mut(&mut self, c: CompId) -> &mut RustToggle {
        match &mut self.rust_control_mut(c).control {
            Control::Toggle(toggle) => toggle,
            _ => panic!("not a RustToggle"),
        }
    }

    /// port: RustToggle.SetValue
    pub fn rust_toggle_set_value(&mut self, c: CompId, value: bool) {
        if value != self.rust_toggle(c).value {
            self.rust_toggle_mut(c).value = value;
            self.rust_toggle_apply_styles(c);
        }
    }

    /// port: RustToggle.OnPointerDown
    pub fn rust_toggle_on_pointer_down(&mut self, c: CompId) {
        let value = !self.rust_toggle(c).value;
        self.rust_toggle_mut(c).value = value;
        self.raise(c, "OnChanged", EventArg::Bool(value));
        self.raise(c, if value { "OnToggledOn" } else { "OnToggledOff" }, EventArg::None);
        if let Some(anim) = self.rust_toggle(c).anim {
            self.stop_coroutine(anim);
        }
        let toggle = self.rust_toggle(c).clone();
        let Some(handle) = toggle.handle else {
            self.logged_exceptions += 1;
            return;
        };
        let rt = &self.nodes[handle.node].rt;
        let mut animation = ToggleAnimation {
            handle_min: [rt.anchor_min[0], if !value { 0.0 } else { 1.0 - toggle.slider_width }],
            handle_max: [rt.anchor_max[0], if !value { toggle.slider_width } else { 1.0 }],
            time: 0.0,
            bg: self.image_on(c.node),
        };
        let id = self.next_routine_id();
        if self.rust_toggle_animate_body(c, &mut animation) {
            self.coroutines.push((c, id, Routine::ToggleAnimate(animation)));
        }
        self.rust_toggle_mut(c).anim = Some(id);
    }

    /// One MoveNext of AnimateTo after its first: the loop's increment, then its body.
    pub(crate) fn rust_toggle_animate_step(&mut self, c: CompId, animation: &mut ToggleAnimation) -> bool {
        animation.time += self.unscaled_delta_time;
        self.rust_toggle_animate_body(c, animation)
    }

    /// port: RustToggle.AnimateTo — from the loop condition to the yield; false once the routine has ended.
    fn rust_toggle_animate_body(&mut self, c: CompId, animation: &mut ToggleAnimation) -> bool {
        if !(animation.time < ANIM_TIME) {
            self.rust_toggle_mut(c).anim = None;
            self.rust_toggle_apply_styles(c);
            return false;
        }
        let toggle = self.rust_toggle(c).clone();
        let (Some(current_style_collection), Some(text_on), Some(text_off), Some(handle), Some(bg)) =
            (self.rust_control_current_style_collection(c), toggle.text_on, toggle.text_off, toggle.handle, animation.bg)
        else {
            self.logged_exceptions += 1;
            return false;
        };
        let num = animation.time / ANIM_TIME;
        let fg = current_style_collection.fg;
        let alpha = toggle.text_alpha_when_disabled;
        self.text_set_color(text_on, color_lerp(self.text(text_on).color, with_alpha(fg, if toggle.value { 1.0 } else { alpha }), num));
        self.text_set_color(text_off, color_lerp(self.text(text_off).color, with_alpha(fg, if !toggle.value { 1.0 } else { alpha }), num));
        self.graphic_set_color(handle, color_lerp(self.graphic_color(handle), with_alpha(fg, 1.0 - alpha), num));
        self.graphic_set_color(bg, color_lerp(self.graphic_color(bg), current_style_collection.bg, num));
        let mut anchor_max = self.nodes[handle.node].rt.anchor_max;
        anchor_max[0] = lerp(animation.handle_max[0], animation.handle_max[1], num * (2.0 - num));
        self.set_anchor_max(handle.node, anchor_max);
        let mut anchor_min = self.nodes[handle.node].rt.anchor_min;
        anchor_min[0] = lerp(animation.handle_min[0], animation.handle_min[1], num * (2.0 - num));
        self.set_anchor_min(handle.node, anchor_min);
        true
    }

    /// port: RustToggle.ApplyStyles
    pub(crate) fn rust_toggle_apply_styles(&mut self, c: CompId) {
        let toggle = self.rust_toggle(c).clone();
        if toggle.anim.is_some() {
            return;
        }
        let Some(current_style_collection) = self.rust_control_current_style_collection(c) else { return };
        let (Some(handle), Some(image), Some(text_on), Some(text_off)) = (toggle.handle, self.image_on(c.node), toggle.text_on, toggle.text_off) else {
            self.logged_exceptions += 1;
            return;
        };
        let mut anchor_min = self.nodes[handle.node].rt.anchor_min;
        anchor_min[0] = if !toggle.value { 0.0 } else { 1.0 - toggle.slider_width };
        self.set_anchor_min(handle.node, anchor_min);
        let mut anchor_max = self.nodes[handle.node].rt.anchor_max;
        anchor_max[0] = if !toggle.value { toggle.slider_width } else { 1.0 };
        self.set_anchor_max(handle.node, anchor_max);
        self.graphic_set_color(image, current_style_collection.bg);
        let on_max = self.nodes[text_on.node].rt.anchor_max;
        self.set_anchor_max(text_on.node, [1.0 - toggle.slider_width, on_max[1]]);
        // gotcha: the original reads TextOn's anchorMin for TextOff's.
        let on_min = self.nodes[text_on.node].rt.anchor_min;
        self.set_anchor_min(text_off.node, [toggle.slider_width, on_min[1]]);
        let fg = current_style_collection.fg;
        let alpha = toggle.text_alpha_when_disabled;
        self.text_set_color(text_on, with_alpha(fg, if toggle.value { 1.0 } else { alpha }));
        self.text_set_color(text_off, with_alpha(fg, if !toggle.value { 1.0 } else { alpha }));
        self.graphic_set_color(handle, with_alpha(fg, 1.0 - alpha));
    }
}

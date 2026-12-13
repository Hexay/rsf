//! RustButton.ApplyStyle's two local functions: a colour or a gradient set at once, or tweened by LeanTween
//! when the style asset says so (`StyleAsset.ShouldTween`).

use std::rc::Rc;

use rsf_leantween::lean_tween_type::ANIMATION_CURVE;
use rsf_unity::mathf::clamp01;

use crate::graphic::{Color, color_lerp};
use crate::lean_tween::TweenCallback;
use crate::rust_style::{StyleColorSet, TweenGroup};
use crate::tree::{CompId, Ui};

/// What the gradient tween's `setOnUpdate` closure captured.
#[derive(Clone, Debug, PartialEq)]
pub struct GradientTween {
    pub gradient: CompId,
    pub from_start: Color,
    pub to_start: Color,
    pub from_end: Color,
    pub to_end: Color,
    pub from_offset: f32,
    pub to_offset: f32,
}

/// port: Mathf.Lerp
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * clamp01(t)
}

impl Ui {
    /// The head of RustButton.ApplyStyle: a tweening style first cancels what the last call started. Returns that style's transition.
    pub(crate) fn rust_button_cancel_pending_tweens(&mut self, c: CompId) -> Option<TweenGroup> {
        let transition = self.rust_control_styles(c).filter(|styles| styles.tween).map(|styles| styles.transition)?;
        for pending_tween_id in std::mem::take(&mut self.rust_button_mut(c).pending_tween_ids) {
            rsf_leantween::cancel(self, pending_tween_id, false);
        }
        Some(transition)
    }

    /// `lTDescr.setEase(Styles.Transition.Curve)` or `.setEase(Styles.Transition.Ease)`
    fn set_transition_ease(&mut self, tween: usize, transition: TweenGroup) {
        if transition.ease == ANIMATION_CURVE {
            let curve = transition.curve.and_then(|curve| self.tweens.curves.get(curve).cloned());
            self.tweens.lean_tween.tweens[tween].set_ease_curve(curve);
        } else {
            self.tweens.lean_tween.set_ease(tween, transition.ease);
        }
    }

    /// port: RustButton.<ApplyStyle>g__SetColor|0 — gotcha: with LeanTween's pool full the original throws; this sets nothing.
    pub(crate) fn rust_button_set_color(&mut self, c: CompId, graphic: CompId, from: Color, target: Color, transition: Option<TweenGroup>) {
        let Some(transition) = transition else { return self.graphic_set_color(graphic, target) };
        let Some(tween) = self.tweens.lean_tween.color(graphic.node, target, transition.duration) else { return };
        self.tweens.lean_tween.tweens[tween].set_from_color(from).set_on_update_color(TweenCallback::GraphicColor(graphic));
        self.set_transition_ease(tween, transition);
        let unique_id = self.tweens.lean_tween.tweens[tween].unique_id();
        self.rust_button_mut(c).pending_tween_ids.push(unique_id);
    }

    /// port: RustButton.<ApplyStyle>g__SetGradientColors|1 — gotcha: this tween's id is not kept, so the next ApplyStyle does not cancel it.
    pub(crate) fn rust_button_set_gradient_colors(&mut self, gradient: CompId, style: &StyleColorSet, transition: Option<TweenGroup>) {
        let Some(transition) = transition else {
            self.ui_gradient_set_color1(gradient, style.bg_start);
            self.ui_gradient_set_color2(gradient, style.bg_end);
            return self.ui_gradient_set_offset(gradient, style.bg_offset);
        };
        let from = self.ui_gradient(gradient);
        let captured = GradientTween {
            gradient,
            from_start: from.color1,
            to_start: style.bg_start,
            from_end: from.color2,
            to_end: style.bg_end,
            from_offset: from.offset,
            to_offset: style.bg_offset,
        };
        let Some(tween) = self.tweens.lean_tween.value(gradient.node, 0.0, 1.0, transition.duration) else { return };
        self.tweens.lean_tween.tweens[tween].set_on_update(TweenCallback::Gradient(Rc::new(captured)));
        self.set_transition_ease(tween, transition);
    }

    /// The gradient tween's `setOnUpdate` closure.
    pub(crate) fn rust_button_gradient_tween_update(&mut self, captured: &GradientTween, t: f32) {
        self.ui_gradient_set_color1(captured.gradient, color_lerp(captured.from_start, captured.to_start, t));
        self.ui_gradient_set_color2(captured.gradient, color_lerp(captured.from_end, captured.to_end, t));
        self.ui_gradient_set_offset(captured.gradient, lerp(captured.from_offset, captured.to_offset, t));
    }
}

//! Coffee.UIEffects.UIGradient as a value store: the properties RustButton writes. Its mesh half (ModifyMesh) is not ported.

use rsf_unity::mathf::EPSILON;

use crate::color_block::color_eq;
use crate::graphic::Color;
use crate::tree::{CompId, Kind, Ui};

#[derive(Clone, Debug, PartialEq)]
pub struct UiGradient {
    /// `UIGradient.Direction` as its integer.
    pub direction: i32,
    pub color1: Color,
    pub color2: Color,
    /// `m_Offset1`
    pub offset: f32,
}

impl Default for UiGradient {
    fn default() -> Self {
        Self { direction: 0, color1: [1.0; 4], color2: [1.0; 4], offset: 0.0 }
    }
}

fn max(a: f32, b: f32) -> f32 {
    if a > b { a } else { b }
}

/// port: Mathf.Approximately
fn approximately(a: f32, b: f32) -> bool {
    (b - a).abs() < max(1e-6 * max(a.abs(), b.abs()), EPSILON * 8.0)
}

impl Ui {
    pub fn ui_gradient(&self, c: CompId) -> &UiGradient {
        match &self.comp(c).kind {
            Kind::UiGradient(g) => g,
            _ => panic!("not a UIGradient"),
        }
    }

    fn ui_gradient_mut(&mut self, c: CompId) -> &mut UiGradient {
        match &mut self.comp_mut(c).kind {
            Kind::UiGradient(g) => g,
            _ => panic!("not a UIGradient"),
        }
    }

    /// port: UIGradient.set_direction
    pub(crate) fn ui_gradient_set_direction(&mut self, c: CompId, value: i32) {
        if self.ui_gradient(c).direction != value {
            self.ui_gradient_mut(c).direction = value;
        }
    }

    /// port: UIGradient.set_color1
    pub(crate) fn ui_gradient_set_color1(&mut self, c: CompId, value: Color) {
        if !color_eq(self.ui_gradient(c).color1, value) {
            self.ui_gradient_mut(c).color1 = value;
        }
    }

    /// port: UIGradient.set_color2
    pub(crate) fn ui_gradient_set_color2(&mut self, c: CompId, value: Color) {
        if !color_eq(self.ui_gradient(c).color2, value) {
            self.ui_gradient_mut(c).color2 = value;
        }
    }

    /// port: UIGradient.set_offset
    pub(crate) fn ui_gradient_set_offset(&mut self, c: CompId, value: f32) {
        if !approximately(self.ui_gradient(c).offset, value) {
            self.ui_gradient_mut(c).offset = value;
        }
    }
}

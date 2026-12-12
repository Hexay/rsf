//! `ColorBlock`: a Selectable's tint per state.

use crate::graphic::Color;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColorBlock {
    pub normal_color: Color,
    pub highlighted_color: Color,
    pub pressed_color: Color,
    pub selected_color: Color,
    pub disabled_color: Color,
    pub color_multiplier: f32,
    pub fade_duration: f32,
}

impl Default for ColorBlock {
    /// `ColorBlock.defaultColorBlock`
    fn default() -> Self {
        let c32 = |r: u8, g: u8, b: u8, a: u8| [r, g, b, a].map(|v| f32::from(v) / 255.0);
        Self {
            normal_color: c32(255, 255, 255, 255),
            highlighted_color: c32(245, 245, 245, 255),
            pressed_color: c32(200, 200, 200, 255),
            selected_color: c32(245, 245, 245, 255),
            disabled_color: c32(200, 200, 200, 128),
            color_multiplier: 1.0,
            fade_duration: 0.1,
        }
    }
}

/// port: Color.op_Equality
pub(crate) fn color_eq(lhs: Color, rhs: Color) -> bool {
    let [num, num2, num3, num4] = [0, 1, 2, 3].map(|i| lhs[i] - rhs[i]);
    num * num + num2 * num2 + num3 * num3 + num4 * num4 < 9.999_999_4e-11
}

impl ColorBlock {
    /// port: ColorBlock.Equals
    pub(crate) fn equals(&self, other: &ColorBlock) -> bool {
        color_eq(self.normal_color, other.normal_color)
            && color_eq(self.highlighted_color, other.highlighted_color)
            && color_eq(self.pressed_color, other.pressed_color)
            && color_eq(self.selected_color, other.selected_color)
            && color_eq(self.disabled_color, other.disabled_color)
            && self.color_multiplier == other.color_multiplier
            && self.fade_duration == other.fade_duration
    }
}

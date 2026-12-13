//! Sprite and texture metrics as a graphic's mesh reads them. Every value is an input (what the asset
//! holds, or what Unity's native side derives from it): nothing here is computed.

use crate::tree::{Rect, Vec2};
use crate::vertex_helper::Vec4;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Texture {
    /// Which asset this is: Unity compares objects, not metrics.
    pub id: u32,
    pub width: i32,
    pub height: i32,
    /// `Texture.texelSize`
    pub texel_size: Vec2,
    /// `wrapMode == TextureWrapMode.Repeat`
    pub wrap_repeat: bool,
}

impl Texture {
    /// `Graphic.s_WhiteTexture` as the oracle's stand-in makes it (UI-PORT.md § Native model).
    pub const WHITE: Texture = Texture { id: u32::MAX, width: 4, height: 4, texel_size: [0.25; 2], wrap_repeat: false };
}

#[derive(Clone, Debug, PartialEq)]
pub struct Sprite {
    pub id: u32,
    pub rect: Rect,
    /// left, bottom, right, top
    pub border: Vec4,
    pub pixels_per_unit: f32,
    pub texture: Option<Texture>,
    pub packed: bool,
    /// `DataUtility.GetOuterUV`
    pub outer_uv: Vec4,
    /// `DataUtility.GetInnerUV`
    pub inner_uv: Vec4,
    /// `DataUtility.GetPadding`
    pub padding: Vec4,
}

impl Sprite {
    /// port: DataUtility.GetMinSize
    pub fn min_size(&self) -> Vec2 {
        [self.border[0] + self.border[2], self.border[1] + self.border[3]]
    }
}

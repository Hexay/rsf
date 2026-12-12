//! Value types and enum constants shared by the port. Enums are their C# integer values: the
//! original mixes them with bit tests and casts.

use std::ops::{Add, AddAssign, Div, Sub, SubAssign};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct V2 {
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct V3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct V4 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub w: f32,
}

pub const fn v2(x: f32, y: f32) -> V2 {
    V2 { x, y }
}

pub const fn v3(x: f32, y: f32, z: f32) -> V3 {
    V3 { x, y, z }
}

impl Add for V3 {
    type Output = V3;
    fn add(self, o: V3) -> V3 {
        v3(self.x + o.x, self.y + o.y, self.z + o.z)
    }
}

impl Sub for V3 {
    type Output = V3;
    fn sub(self, o: V3) -> V3 {
        v3(self.x - o.x, self.y - o.y, self.z - o.z)
    }
}

impl AddAssign for V3 {
    fn add_assign(&mut self, o: V3) {
        *self = *self + o;
    }
}

impl SubAssign for V3 {
    fn sub_assign(&mut self, o: V3) {
        *self = *self - o;
    }
}

impl Div<f32> for V3 {
    type Output = V3;
    fn div(self, d: f32) -> V3 {
        v3(self.x / d, self.y / d, self.z / d)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Color32 {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color32 {
    pub const WHITE: Color32 = Color32 { r: 255, g: 255, b: 255, a: 255 };

    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }
}

/// `TMP_Offset`; field order = the original's (left, right, top, bottom).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Offset {
    pub left: f32,
    pub right: f32,
    pub top: f32,
    pub bottom: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HighlightState {
    pub color: Color32,
    pub padding: Offset,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Extents {
    pub min: V2,
    pub max: V2,
}

/// `FontStyles` bits.
pub mod style {
    pub const NORMAL: i32 = 0;
    pub const BOLD: i32 = 1;
    pub const ITALIC: i32 = 2;
    pub const UNDERLINE: i32 = 4;
    pub const LOWER_CASE: i32 = 8;
    pub const UPPER_CASE: i32 = 0x10;
    pub const SMALL_CAPS: i32 = 0x20;
    pub const STRIKETHROUGH: i32 = 0x40;
    pub const SUPERSCRIPT: i32 = 0x80;
    pub const SUBSCRIPT: i32 = 0x100;
    pub const HIGHLIGHT: i32 = 0x200;
}

/// `FontWeight` values.
pub mod weight {
    pub const REGULAR: i32 = 400;
    pub const BOLD: i32 = 700;
}

/// `HorizontalAlignmentOptions` / `VerticalAlignmentOptions`.
pub mod align {
    pub const LEFT: i32 = 1;
    pub const CENTER: i32 = 2;
    pub const RIGHT: i32 = 4;
    pub const JUSTIFIED: i32 = 8;
    pub const FLUSH: i32 = 0x10;
    pub const GEOMETRY: i32 = 0x20;
    pub const TOP: i32 = 0x100;
    pub const MIDDLE: i32 = 0x200;
    pub const BOTTOM: i32 = 0x400;
    pub const BASELINE: i32 = 0x800;
    pub const V_GEOMETRY: i32 = 0x1000;
    pub const CAPLINE: i32 = 0x2000;
}

/// `TextOverflowModes`.
pub mod overflow {
    pub const OVERFLOW: i32 = 0;
    pub const ELLIPSIS: i32 = 1;
    pub const MASKING: i32 = 2;
    pub const TRUNCATE: i32 = 3;
    pub const SCROLL_RECT: i32 = 4;
    pub const PAGE: i32 = 5;
    pub const LINKED: i32 = 6;
}

/// `TextWrappingModes`.
pub mod wrap {
    pub const NO_WRAP: i32 = 0;
    pub const NORMAL: i32 = 1;
    pub const PRESERVE_WHITESPACE: i32 = 2;
    pub const PRESERVE_WHITESPACE_NO_WRAP: i32 = 3;
}

/// `TextureMappingOptions`.
pub mod mapping {
    pub const CHARACTER: i32 = 0;
    pub const LINE: i32 = 1;
    pub const PARAGRAPH: i32 = 2;
    pub const MATCH_ASPECT: i32 = 3;
}

/// `OTL_FeatureTag`.
pub mod feature {
    pub const KERN: u32 = 0x6b65_726e;
    pub const LIGA: u32 = 0x6c69_6761;
    pub const MARK: u32 = 0x6d61_726b;
    pub const MKMK: u32 = 0x6d6b_6d6b;
}

/// `Mathf.Clamp`; unlike `f32::clamp` it takes min > max.
pub fn clamp(value: f32, min: f32, max: f32) -> f32 {
    if value < min {
        min
    } else if value > max {
        max
    } else {
        value
    }
}

/// `Mathf.Max` / `Mathf.Min`: `a > b ? a : b`, so a NaN `a` yields `b`.
pub fn max(a: f32, b: f32) -> f32 {
    if a > b { a } else { b }
}

pub fn min(a: f32, b: f32) -> f32 {
    if a < b { a } else { b }
}

pub const LARGE_POSITIVE_FLOAT: f32 = 32767.0;
pub const LARGE_NEGATIVE_FLOAT: f32 = -32767.0;
pub const LARGE_POSITIVE_V2: V2 = v2(2.147_483_6e9, 2.147_483_6e9);
pub const LARGE_NEGATIVE_V2: V2 = v2(-2.147_483_6e9, -2.147_483_6e9);

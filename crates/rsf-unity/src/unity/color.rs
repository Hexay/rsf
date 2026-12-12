//! `UnityEngine.Vector4` and `Color` as values, with their managed constructors, constants and conversions
//! (unity-26139947 decompile, `UnityEngine/{Vector4,Color}.cs`): field copies only, no arithmetic.
//! `rsre emit` computes with these types (research/emit/DESIGN.md § Values).

use rsf_physics::Vec3;

use super::structs::Vec2;

/// A `UnityEngine.Vector4`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vec4 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub w: f32,
}

impl Vec4 {
    pub const ZERO: Self = Self { x: 0.0, y: 0.0, z: 0.0, w: 0.0 };

    pub fn to_array(self) -> [f32; 4] {
        [self.x, self.y, self.z, self.w]
    }
}

/// A `UnityEngine.Color`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Color {
    pub const CLEAR: Self = Self { r: 0.0, g: 0.0, b: 0.0, a: 0.0 };
}

/// port: Vector4..ctor(float,float,float,float)
#[cover]
pub fn vec4(x: f32, y: f32, z: f32, w: f32) -> Vec4 {
    Vec4 { x, y, z, w }
}

/// port: Vector4.zero
#[cover]
pub fn zero4() -> Vec4 {
    Vec4::ZERO
}

/// port: Vector4.op_Implicit(Vector3) — to `Vector4` (w = 0).
#[cover]
pub fn vec4_from_v3(v: Vec3) -> Vec4 {
    vec4(v.x, v.y, v.z, 0.0)
}

/// port: Vector4.op_Implicit(Vector2) — to `Vector4` (z = w = 0).
#[cover]
pub fn vec4_from_vec2(v: Vec2) -> Vec4 {
    vec4(v.x, v.y, 0.0, 0.0)
}

/// port: Color..ctor(float,float,float,float)
#[cover]
pub fn color(r: f32, g: f32, b: f32, a: f32) -> Color {
    Color { r, g, b, a }
}

/// port: Color..ctor(float,float,float) — alpha 1.
#[cover]
pub fn color_rgb(r: f32, g: f32, b: f32) -> Color {
    color(r, g, b, 1.0)
}

/// port: Color.op_Implicit(Vector4) — to `Color` (r, g, b, a = x, y, z, w).
#[cover]
pub fn color_from_vec4(v: Vec4) -> Color {
    color(v.x, v.y, v.z, v.w)
}

/// port: Color.red
#[cover]
pub fn red() -> Color {
    color(1.0, 0.0, 0.0, 1.0)
}

/// port: Color.green
#[cover]
pub fn green() -> Color {
    color(0.0, 1.0, 0.0, 1.0)
}

/// port: Color.blue
#[cover]
pub fn blue() -> Color {
    color(0.0, 0.0, 1.0, 1.0)
}

/// port: Color.white
#[cover]
pub fn white() -> Color {
    color(1.0, 1.0, 1.0, 1.0)
}

/// port: Color.black
#[cover]
pub fn black() -> Color {
    color(0.0, 0.0, 0.0, 1.0)
}

/// port: Color.yellow — g is `47f / 51f` as the compiler folded it.
#[cover]
pub fn yellow() -> Color {
    color(1.0, 47.0 / 51.0, 0.015_686_275, 1.0)
}

/// port: Color.cyan
#[cover]
pub fn cyan() -> Color {
    color(0.0, 1.0, 1.0, 1.0)
}

/// port: Color.magenta
#[cover]
pub fn magenta() -> Color {
    color(1.0, 0.0, 1.0, 1.0)
}

/// port: Color.clear
#[cover]
pub fn clear() -> Color {
    Color::CLEAR
}

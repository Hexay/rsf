//! `MapHelper`: map grid cells ("D12") ↔ world positions (MapHelper.cs). `world_size` is
//! `World.Size`; note `World.Size / num2` is an integer division. Breadth pass: unwired.

use crate::math::Vec3;
use crate::math::mathf::floor_to_int;

/// `146.28572f`: the nominal grid cell size.
const CELL: f32 = 146.28572;

/// `(cells per side, cell size)`.
fn grid(world_size: u32) -> (i32, f32) {
    let num2 = floor_to_int((f64::from(world_size as f32) / f64::from(CELL) + f64::from(0.001f32)) as f32);
    // TODO(exact): num2 == 0 (world under 146 m) divides by zero in vanilla.
    let num3 = (world_size / num2.max(1) as u32) as f32;
    (num2, num3)
}

/// `new Vector2(-(float)Size / 2, (float)Size / 2)`.
fn origin(world_size: u32) -> (f32, f32) {
    ((-(i64::from(world_size)) as f32) / 2.0, world_size as f32 / 2.0)
}

/// port: MapHelper.StringToGrid — letters (base 26, `a` = 1) then digits; `None` otherwise.
#[crate::probe::hit]
pub fn string_to_grid(text: &str) -> Option<(i32, i32)> {
    let split = text.find(|c: char| !c.is_ascii_alphabetic())?;
    let (letters, digits) = text.split_at(split);
    if letters.is_empty() || digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let mut num: i32 = 0;
    for c in letters.to_lowercase().chars() {
        num = num.wrapping_mul(26).wrapping_add(c as i32 - 97 + 1);
    }
    num = num.wrapping_sub(1);
    let y = digits.parse::<i32>().ok()?;
    Some((num, y))
}

/// port: MapHelper.GridToPosition — the cell's centre at y 0.
#[crate::probe::hit]
pub fn grid_to_position(world_size: u32, grid_xy: (i32, i32)) -> Vec3 {
    let (_, num3) = grid(world_size);
    let (ox, oy) = origin(world_size);
    let vx = (f64::from(grid_xy.0 as f32) * f64::from(num3)) as f32;
    let vy = (f64::from(grid_xy.1 as f32) * f64::from(num3)) as f32;
    let half = num3 / 2.0;
    let neg_half = num3 / -2.0;
    Vec3::new((ox + vx) + half, 0.0, (oy - vy) + neg_half)
}

/// port: MapHelper.StringToPosition
#[crate::probe::hit]
pub fn string_to_position(world_size: u32, text: &str) -> Option<Vec3> {
    string_to_grid(text).map(|g| grid_to_position(world_size, g))
}

/// port: MapHelper.PositionToGrid
#[crate::probe::hit]
pub fn position_to_grid(world_size: u32, position: Vec3) -> (i32, i32) {
    let (_, num3) = grid(world_size);
    let (ox, oy) = origin(world_size);
    let vx = position.x - ox;
    let vy = oy - position.z;
    (floor_to_int(vx / num3), floor_to_int(vy / num3))
}

/// port: MapHelper.GridToString — column letters (A, …, Z, AA, …) then the row.
#[crate::probe::hit]
pub fn grid_to_string(grid_xy: (i32, i32)) -> String {
    let mut num = grid_xy.0.max(0) + 1;
    let mut text = String::new();
    while num > 0 {
        num -= 1;
        text.insert(0, (65 + num % 26) as u8 as char);
        num /= 26;
    }
    format!("{text}{}", grid_xy.1)
}

/// port: MapHelper.PositionToString
#[crate::probe::hit]
pub fn position_to_string(world_size: u32, position: Vec3) -> String {
    grid_to_string(position_to_grid(world_size, position))
}

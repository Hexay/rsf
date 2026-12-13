//! Image.GenerateTiledSprite. The tile-limit branch ("Too many sprite tiles") is ported without a vector:
//! the oracle drops a scenario that logs.

use crate::image::{GraphicGeometry, Image, add_quad};
use crate::tree::Vec2;
use crate::vertex_helper::{VertexHelper, color32};

fn at(position: Vec2, x: f32, y: f32) -> Vec2 {
    [x + position[0], y + position[1]]
}

impl Image {
    /// port: Image.GenerateTiledSprite — true when it logs the tile-limit error.
    pub(crate) fn generate_tiled_sprite(&mut self, g: &GraphicGeometry, to_fill: &mut VertexHelper) -> bool {
        let has_border = self.has_border();
        let Some(sprite) = self.active_sprite() else { return false };
        let (outer, inner, border, size) = (sprite.outer_uv, sprite.inner_uv, sprite.border, sprite.rect.size());
        let clamps = sprite.packed || sprite.texture.is_some_and(|t| !t.wrap_repeat);
        let r = g.pixel_adjusted_rect;
        let position = [r.x, r.y];
        let per_unit = self.multiplied_pixels_per_unit(g);
        let mut num = (size[0] - border[0] - border[2]) / per_unit;
        let per_unit = self.multiplied_pixels_per_unit(g);
        let mut num2 = (size[1] - border[1] - border[3]) / per_unit;
        let per_unit = self.multiplied_pixels_per_unit(g);
        let border = Self::adjusted_borders(border.map(|v| v / per_unit), g);
        let uv_min = [inner[0], inner[1]];
        let uv_far = [inner[2], inner[3]];
        let x = border[0];
        let num3 = r.width - border[2];
        let y = border[1];
        let num4 = r.height - border[3];
        to_fill.clear();
        let mut uv_max = uv_far;
        if num <= 0.0 {
            num = num3 - x;
        }
        if num2 <= 0.0 {
            num2 = num4 - y;
        }
        let color = color32(g.color);
        if !(has_border || clamps) {
            let b = [(num3 - x) / num, (num4 - y) / num2];
            if self.fill_center {
                add_quad(to_fill, at(position, x, y), at(position, num3, num4), color, [uv_min[0] * b[0], uv_min[1] * b[1]], [uv_far[0] * b[0], uv_far[1] * b[1]]);
            }
            return false;
        }
        let mut logged = false;
        let (mut num5, mut num6) = (0i64, 0i64);
        if self.fill_center {
            num5 = f64::from((num3 - x) / num).ceil() as i64;
            num6 = f64::from((num4 - y) / num2).ceil() as i64;
            let num7 = if has_border { (num5 as f64 + 2.0) * (num6 as f64 + 2.0) * 4.0 } else { num5.wrapping_mul(num6) as f64 * 4.0 };
            if num7 > 65000.0 {
                logged = true;
                let num8 = if has_border { (num5 as f64 + 2.0) / (num6 as f64 + 2.0) } else { num5 as f64 / num6 as f64 };
                let mut num9 = (16250.0 / num8).sqrt();
                let mut num10 = num9 * num8;
                if has_border {
                    num9 -= 2.0;
                    num10 -= 2.0;
                }
                num5 = num9.floor() as i64;
                num6 = num10.floor() as i64;
                num = (num3 - x) / num5 as f32;
                num2 = (num4 - y) / num6 as f32;
            }
        } else if has_border {
            num5 = f64::from((num3 - x) / num).ceil() as i64;
            num6 = f64::from((num4 - y) / num2).ceil() as i64;
            if (num6.wrapping_add(num5) as f64 + 2.0) * 2.0 * 4.0 > 65000.0 {
                logged = true;
                let num11 = num5 as f64 / num6 as f64;
                let num12 = (16250.0 - 4.0) / (2.0 * (1.0 + num11));
                let d = num12 * num11;
                num5 = num12.floor() as i64;
                num6 = d.floor() as i64;
                num = (num3 - x) / num5 as f32;
                num2 = (num4 - y) / num6 as f32;
            }
        }
        if self.fill_center {
            for row in 0..num6 {
                let num14 = y + row as f32 * num2;
                let mut num15 = y + (row + 1) as f32 * num2;
                if num15 > num4 {
                    uv_max[1] = uv_min[1] + (uv_far[1] - uv_min[1]) * (num4 - num14) / (num15 - num14);
                    num15 = num4;
                }
                uv_max[0] = uv_far[0];
                for column in 0..num5 {
                    let num17 = x + column as f32 * num;
                    let mut num18 = x + (column + 1) as f32 * num;
                    if num18 > num3 {
                        uv_max[0] = uv_min[0] + (uv_far[0] - uv_min[0]) * (num3 - num17) / (num18 - num17);
                        num18 = num3;
                    }
                    add_quad(to_fill, at(position, num17, num14), at(position, num18, num15), color, uv_min, uv_max);
                }
            }
        }
        if !has_border {
            return logged;
        }
        uv_max = uv_far;
        for row in 0..num6 {
            let num20 = y + row as f32 * num2;
            let mut num21 = y + (row + 1) as f32 * num2;
            if num21 > num4 {
                uv_max[1] = uv_min[1] + (uv_far[1] - uv_min[1]) * (num4 - num20) / (num21 - num20);
                num21 = num4;
            }
            add_quad(to_fill, at(position, 0.0, num20), at(position, x, num21), color, [outer[0], uv_min[1]], [uv_min[0], uv_max[1]]);
            add_quad(to_fill, at(position, num3, num20), at(position, r.width, num21), color, [uv_far[0], uv_min[1]], [outer[2], uv_max[1]]);
        }
        uv_max = uv_far;
        for column in 0..num5 {
            let num23 = x + column as f32 * num;
            let mut num24 = x + (column + 1) as f32 * num;
            if num24 > num3 {
                uv_max[0] = uv_min[0] + (uv_far[0] - uv_min[0]) * (num3 - num23) / (num24 - num23);
                num24 = num3;
            }
            add_quad(to_fill, at(position, num23, 0.0), at(position, num24, y), color, [uv_min[0], outer[1]], [uv_max[0], uv_min[1]]);
            add_quad(to_fill, at(position, num23, num4), at(position, num24, r.height), color, [uv_min[0], uv_far[1]], [uv_max[0], outer[3]]);
        }
        add_quad(to_fill, at(position, 0.0, 0.0), at(position, x, y), color, [outer[0], outer[1]], uv_min);
        add_quad(to_fill, at(position, num3, 0.0), at(position, r.width, y), color, [uv_far[0], outer[1]], [outer[2], uv_min[1]]);
        add_quad(to_fill, at(position, 0.0, num4), at(position, x, r.height), color, [outer[0], uv_far[1]], [uv_min[0], outer[3]]);
        add_quad(to_fill, at(position, num3, num4), at(position, r.width, r.height), color, uv_far, [outer[2], outer[3]]);
        logged
    }
}

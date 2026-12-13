//! Image.GenerateFilledSprite and the radial cut.

use rsf_unity::mathf;

use crate::image::{FillMethod, GraphicGeometry, Image, add_quad_corners};
use crate::vertex_helper::{Vec3, VertexHelper, color32, lerp};

/// The corners of a quad as the fill writes them: bottom-left, top-left, top-right, bottom-right.
fn corners(x: [f32; 2], y: [f32; 2]) -> [Vec3; 4] {
    [[x[0], y[0], 0.0], [x[0], y[1], 0.0], [x[1], y[1], 0.0], [x[1], y[0], 0.0]]
}

/// The sub-quad of `from` between the fractions `tx` and `ty` of its extent.
fn sub_quad(from: [f32; 4], tx: [f32; 2], ty: [f32; 2]) -> [Vec3; 4] {
    corners([lerp(from[0], from[2], tx[0]), lerp(from[0], from[2], tx[1])], [lerp(from[1], from[3], ty[0]), lerp(from[1], from[3], ty[1])])
}

/// port: Image.RadialCut(Vector3[],Vector3[],float,bool,int)
fn radial_cut(xy: &mut [Vec3; 4], uv: &mut [Vec3; 4], fill: f32, mut invert: bool, corner: usize) -> bool {
    if fill < 0.001 {
        return false;
    }
    if (corner & 1) == 1 {
        invert = !invert;
    }
    if !invert && fill > 0.999 {
        return true;
    }
    let mut num = mathf::clamp01(fill);
    if invert {
        num = 1.0 - num;
    }
    num *= std::f32::consts::FRAC_PI_2;
    let cos = mathf::cos(num);
    let sin = mathf::sin(num);
    radial_cut_corner(xy, cos, sin, invert, corner);
    radial_cut_corner(uv, cos, sin, invert, corner);
    true
}

/// port: Image.RadialCut(Vector3[],float,float,bool,int)
fn radial_cut_corner(xy: &mut [Vec3; 4], mut cos: f32, mut sin: f32, invert: bool, corner: usize) {
    let num = (corner + 1) % 4;
    let num2 = (corner + 2) % 4;
    let num3 = (corner + 3) % 4;
    if (corner & 1) == 1 {
        if sin > cos {
            cos /= sin;
            sin = 1.0;
            if invert {
                xy[num][0] = lerp(xy[corner][0], xy[num2][0], cos);
                xy[num2][0] = xy[num][0];
            }
        } else if cos > sin {
            sin /= cos;
            cos = 1.0;
            if !invert {
                xy[num2][1] = lerp(xy[corner][1], xy[num2][1], sin);
                xy[num3][1] = xy[num2][1];
            }
        } else {
            cos = 1.0;
            sin = 1.0;
        }
        if !invert {
            xy[num3][0] = lerp(xy[corner][0], xy[num2][0], cos);
        } else {
            xy[num][1] = lerp(xy[corner][1], xy[num2][1], sin);
        }
        return;
    }
    if cos > sin {
        sin /= cos;
        cos = 1.0;
        if !invert {
            xy[num][1] = lerp(xy[corner][1], xy[num2][1], sin);
            xy[num2][1] = xy[num][1];
        }
    } else if sin > cos {
        cos /= sin;
        sin = 1.0;
        if invert {
            xy[num2][0] = lerp(xy[corner][0], xy[num2][0], cos);
            xy[num3][0] = xy[num2][0];
        }
    } else {
        cos = 1.0;
        sin = 1.0;
    }
    if invert {
        xy[num3][1] = lerp(xy[corner][1], xy[num2][1], sin);
    } else {
        xy[num][0] = lerp(xy[corner][0], xy[num2][0], cos);
    }
}

impl Image {
    /// port: Image.GenerateFilledSprite
    pub(crate) fn generate_filled_sprite(&self, g: &GraphicGeometry, to_fill: &mut VertexHelper, preserve_aspect: bool) {
        to_fill.clear();
        let amount = self.fill_amount;
        if amount < 0.001 {
            return;
        }
        let mut d = self.drawing_dimensions(g, preserve_aspect);
        let mut uv = self.active_sprite().map_or([0.0; 4], |s| s.outer_uv);
        let color = color32(g.color);
        let origin = self.fill_origin;
        match self.fill_method {
            FillMethod::Horizontal => {
                let num5 = (uv[2] - uv[0]) * amount;
                if origin == 1 {
                    d[0] = d[2] - (d[2] - d[0]) * amount;
                    uv[0] = uv[2] - num5;
                } else {
                    d[2] = d[0] + (d[2] - d[0]) * amount;
                    uv[2] = uv[0] + num5;
                }
            }
            FillMethod::Vertical => {
                let num6 = (uv[3] - uv[1]) * amount;
                if origin == 1 {
                    d[1] = d[3] - (d[3] - d[1]) * amount;
                    uv[1] = uv[3] - num6;
                } else {
                    d[3] = d[1] + (d[3] - d[1]) * amount;
                    uv[3] = uv[1] + num6;
                }
            }
            _ => {}
        }
        let whole = (corners([d[0], d[2]], [d[1], d[3]]), corners([uv[0], uv[2]], [uv[1], uv[3]]));
        if !(amount < 1.0) || matches!(self.fill_method, FillMethod::Horizontal | FillMethod::Vertical) {
            return add_quad_corners(to_fill, &whole.0, color, &whole.1);
        }
        let clockwise = self.fill_clockwise;
        match self.fill_method {
            FillMethod::Radial90 => {
                let (mut xy, mut uvs) = whole;
                if radial_cut(&mut xy, &mut uvs, amount, clockwise, origin as usize) {
                    add_quad_corners(to_fill, &xy, color, &uvs);
                }
            }
            FillMethod::Radial180 => {
                for i in 0..2 {
                    let num7 = i32::from(origin > 1);
                    let half = if i == num7 { [0.0, 0.5] } else { [0.5, 1.0] };
                    let (tx, ty) = if origin == 0 || origin == 2 { (half, [0.0, 1.0]) } else { ([0.0, 1.0], if i == num7 { [0.5, 1.0] } else { [0.0, 0.5] }) };
                    let (mut xy, mut uvs) = (sub_quad(d, tx, ty), sub_quad(uv, tx, ty));
                    let value = if clockwise { amount * 2.0 - i as f32 } else { amount * 2.0 - (1 - i) as f32 };
                    if radial_cut(&mut xy, &mut uvs, mathf::clamp01(value), clockwise, ((i + origin + 3) % 4) as usize) {
                        add_quad_corners(to_fill, &xy, color, &uvs);
                    }
                }
            }
            _ => {
                for j in 0..4 {
                    let tx = if j < 2 { [0.0, 0.5] } else { [0.5, 1.0] };
                    let ty = if j == 0 || j == 3 { [0.0, 0.5] } else { [0.5, 1.0] };
                    let (mut xy, mut uvs) = (sub_quad(d, tx, ty), sub_quad(uv, tx, ty));
                    let turn = (j + origin) % 4;
                    let value = if clockwise { amount * 4.0 - turn as f32 } else { amount * 4.0 - (3 - turn) as f32 };
                    if radial_cut(&mut xy, &mut uvs, mathf::clamp01(value), clockwise, ((j + 2) % 4) as usize) {
                        add_quad_corners(to_fill, &xy, color, &uvs);
                    }
                }
            }
        }
    }
}

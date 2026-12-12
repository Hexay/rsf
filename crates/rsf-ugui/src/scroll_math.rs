//! ScrollRect's static bounds / offset math and the CoreModule helpers it runs on (Bounds, SmoothDamp).
//! TODO: the instance half (LateUpdate, scrollbars, layout) needs positions in the native model.

use rsf_unity::mathf;

use crate::tree::Vec2;

pub type Vec3 = [f32; 3];

fn zip(a: Vec3, b: Vec3, f: impl Fn(f32, f32) -> f32) -> Vec3 {
    [f(a[0], b[0]), f(a[1], b[1]), f(a[2], b[2])]
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bounds {
    pub center: Vec3,
    pub extents: Vec3,
}

impl Bounds {
    /// The constructor: Unity stores extents.
    pub fn new(center: Vec3, size: Vec3) -> Self {
        Self { center, extents: size.map(|s| s * 0.5) }
    }

    /// port: Bounds.get_size
    pub fn size(&self) -> Vec3 {
        self.extents.map(|e| e * 2.0)
    }

    /// port: Bounds.get_min
    pub fn min(&self) -> Vec3 {
        zip(self.center, self.extents, |c, e| c - e)
    }

    /// port: Bounds.get_max
    pub fn max(&self) -> Vec3 {
        zip(self.center, self.extents, |c, e| c + e)
    }

    /// port: Bounds.SetMinMax
    pub fn set_min_max(&mut self, min: Vec3, max: Vec3) {
        self.extents = zip(max, min, |a, b| (a - b) * 0.5);
        self.center = zip(min, self.extents, |m, e| m + e);
    }

    /// port: Bounds.Encapsulate(Vector3)
    pub fn encapsulate(&mut self, point: Vec3) {
        self.set_min_max(zip(self.min(), point, mathf::min), zip(self.max(), point, mathf::max));
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MovementType {
    Unrestricted,
    #[default]
    Elastic,
    Clamped,
}

/// port: ScrollRect.InternalCalculateOffset
pub fn internal_calculate_offset(view_bounds: &Bounds, content_bounds: &Bounds, horizontal: bool, vertical: bool, movement_type: MovementType, delta: Vec2) -> Vec2 {
    let mut zero = [0.0; 2];
    if movement_type == MovementType::Unrestricted {
        return zero;
    }
    let mut vector = content_bounds.min();
    let mut vector2 = content_bounds.max();
    if horizontal {
        vector[0] += delta[0];
        vector2[0] += delta[0];
        let num = view_bounds.max()[0] - vector2[0];
        let num2 = view_bounds.min()[0] - vector[0];
        if num2 < -0.001 {
            zero[0] = num2;
        } else if num > 0.001 {
            zero[0] = num;
        }
    }
    if vertical {
        vector[1] += delta[1];
        vector2[1] += delta[1];
        let num3 = view_bounds.max()[1] - vector2[1];
        let num4 = view_bounds.min()[1] - vector[1];
        if num3 > 0.001 {
            zero[1] = num3;
        } else if num4 < -0.001 {
            zero[1] = num4;
        }
    }
    zero
}

/// port: ScrollRect.AdjustBounds
pub fn adjust_bounds(view_bounds: &Bounds, content_pivot: Vec2, content_size: &mut Vec3, content_pos: &mut Vec3) {
    let vector = zip(view_bounds.size(), *content_size, |v, c| v - c);
    for axis in 0..2 {
        if vector[axis] > 0.0 {
            content_pos[axis] -= vector[axis] * (content_pivot[axis] - 0.5);
            content_size[axis] = view_bounds.size()[axis];
        }
    }
}

/// port: Matrix4x4.MultiplyPoint3x4 — `m` column-major, as `Matrix4x4[int]` indexes it.
fn multiply_point_3x4(m: &[f32; 16], point: Vec3) -> Vec3 {
    std::array::from_fn(|row| m[row] * point[0] + m[4 + row] * point[1] + m[8 + row] * point[2] + m[12 + row])
}

/// port: ScrollRect.InternalGetBounds
pub fn internal_get_bounds(corners: &[Vec3; 4], view_world_to_local_matrix: &[f32; 16]) -> Bounds {
    let mut vector = [f32::MAX; 3];
    let mut vector2 = [f32::MIN; 3];
    for &corner in corners {
        let lhs = multiply_point_3x4(view_world_to_local_matrix, corner);
        vector = zip(lhs, vector, mathf::min);
        vector2 = zip(lhs, vector2, mathf::max);
    }
    let mut result = Bounds::new(vector, [0.0; 3]);
    result.encapsulate(vector2);
    result
}

/// port: ScrollRect.RubberDelta
pub fn rubber_delta(over_stretching: f32, view_size: f32) -> f32 {
    (1.0 - 1.0 / (mathf::abs(over_stretching) * 0.55 / view_size + 1.0)) * view_size * mathf::sign(over_stretching)
}

/// port: Mathf.SmoothDamp(float,float,ref float,float,float,float) — strict f32 (rsf-unity's is Mono-wide).
pub fn smooth_damp(current: f32, target: f32, current_velocity: &mut f32, smooth_time: f32, max_speed: f32, delta_time: f32) -> f32 {
    let smooth_time = mathf::max(0.0001, smooth_time);
    let num = 2.0 / smooth_time;
    let num2 = num * delta_time;
    let num3 = 1.0 / (1.0 + num2 + 0.48 * num2 * num2 + 0.235 * num2 * num2 * num2);
    let num4 = current - target;
    let num5 = target;
    let num6 = max_speed * smooth_time;
    let num4 = mathf::clamp(num4, -num6, num6);
    let target = current - num4;
    let num7 = (*current_velocity + num * num4) * delta_time;
    let num8 = *current_velocity;
    *current_velocity = (*current_velocity - num * num7) * num3;
    let mut num9 = target + (num4 + num7) * num3;
    if (num5 - current > 0.0) == (num9 > num5) {
        num9 = num5;
        *current_velocity = if delta_time != 0.0 { (num9 - num5) / delta_time } else { num8 };
    }
    num9
}

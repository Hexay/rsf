//! `PlayerBoat.DragByAngle.GetDrag`: the baked drag per direction of travel (`BakeDragAngles`'
//! spherecast table is physics: an input), lerped by the velocity's signed angle off forward.

use crate::math::{floor_to_int, inverse_lerp, lerp};

pub type V3 = [f32; 3];

fn w(x: f32) -> f64 {
    f64::from(x)
}

fn dot(a: V3, b: V3) -> f32 {
    (w(a[0]) * w(b[0]) + w(a[1]) * w(b[1]) + w(a[2]) * w(b[2])) as f32
}

/// `Vector3.SignedAngle` under Mono.
pub fn signed_angle(from: V3, to: V3, axis: V3) -> f32 {
    let n = (w(dot(from, from)) * w(dot(to, to))).sqrt() as f32;
    let angle = if n < 1e-15 {
        0.0
    } else {
        let c = ((w(dot(from, to)) / w(n)) as f32).clamp(-1.0, 1.0);
        (w(w(c).acos() as f32) * w(57.29578f32)) as f32
    };
    let cx = (w(from[1]) * w(to[2]) - w(from[2]) * w(to[1])) as f32;
    let cy = (w(from[2]) * w(to[0]) - w(from[0]) * w(to[2])) as f32;
    let cz = (w(from[0]) * w(to[1]) - w(from[1]) * w(to[0])) as f32;
    let s = (w(axis[0]) * w(cx) + w(axis[1]) * w(cy) + w(axis[2]) * w(cz)) as f32;
    let sign = if s >= 0.0 { 1.0 } else { -1.0 };
    (w(angle) * sign) as f32
}

/// `Mathf.CeilToInt`
fn ceil_to_int(v: f32) -> i32 {
    w(v).ceil() as i32
}

/// port: PlayerBoat.DragByAngle.GetDrag — no table (not baked yet, or no hull): 1.
pub fn get_drag(table: Option<&(Vec<f32>, i32)>, forward: V3, up: V3, velocity: V3) -> f32 {
    let Some((drags, inc)) = table.filter(|(d, _)| !d.is_empty()) else { return 1.0 };
    let mut a = signed_angle(forward, velocity, up);
    if a < 0.0 {
        a = (w(a) + 360.0) as f32;
    }
    let len = drags.len() as i32;
    let step = *inc as f32;
    let lo = floor_to_int((w(a) / w(step)) as f32) % len;
    let hi = ceil_to_int((w(a) / w(step)) as f32) % len;
    let wrap = if lo > hi { 360.0 } else { 0.0 };
    let t = inverse_lerp((lo * inc) as f32, (w((hi * inc) as f32) + wrap) as f32, a);
    lerp(drags[lo as usize], drags[hi as usize], t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drag_by_direction() {
        let t = (vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0], 45);
        let (f, u) = ([0.0, 0.0, 1.0], [0.0, 1.0, 0.0]);
        assert_eq!(get_drag(None, f, u, [0.0, 0.0, 1.0]), 1.0);
        assert_eq!(get_drag(Some(&t), f, u, [0.0, 0.0, 1.0]), 1.0);
        assert_eq!(get_drag(Some(&t), f, u, [1.0, 0.0, 0.0]), 3.0);
        assert_eq!(get_drag(Some(&t), f, u, [-1.0, 0.0, 0.0]), 7.0);
        assert_eq!(signed_angle(f, [-1.0, 0.0, 0.0], u), -90.0);
    }
}

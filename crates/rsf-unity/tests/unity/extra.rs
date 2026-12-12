//! The round-6 ops (`MathOracleGeometry.cs`): Vector3/Vector2 helpers, Perlin/SmoothStep,
//! RotateTowards and unclamped interpolation, Transform.Rotate, Matrix4x4 and BoundsEx.Transform.

use rsf_physics::{Quat, Vec3, quat, v3};

use rsf_unity::unity::matrix::{self, Bounds, Matrix4x4};
use rsf_unity::unity::{self, transform};
use rsf_unity::{mathf, perlin};

fn q(a: &[f32]) -> Quat {
    quat(a[0], a[1], a[2], a[3])
}

fn v(a: &[f32]) -> Vec3 {
    v3(a[0], a[1], a[2])
}

fn qs(q: Quat) -> Vec<f32> {
    vec![q.x, q.y, q.z, q.w]
}

fn vs(v: Vec3) -> Vec<f32> {
    vec![v.x, v.y, v.z]
}

fn m(a: &[f32]) -> Matrix4x4 {
    std::array::from_fn(|r| std::array::from_fn(|c| a[r * 4 + c]))
}

fn ms(m: &Matrix4x4) -> Vec<f32> {
    m.iter().flatten().copied().collect()
}

/// The matrix and its `rotation`; empty (skipped) where `rotation` takes the unported decomposition.
fn with_rotation(m: &Matrix4x4) -> Vec<f32> {
    [ms(m), qs(matrix::rotation(m))].concat()
}

pub fn inputs(op: &str) -> Option<usize> {
    Some(match op {
        "perlin" => 2,
        "f_lerp_unclamped" | "smooth_step" => 3,
        "clamp_magnitude" | "v2_reflect" => 4,
        "project_on_plane" | "distance_2d" => 6,
        "v_lerp" | "v_slerp" => 7,
        "q_rotate_towards" | "q_unclamped" => 9,
        "m_trs" => 10,
        "v_smooth_damp" | "t_rotate" => 12,
        "m_multiply_point" => 19,
        "m_mul_v4" => 20,
        "bounds_transform" => 22,
        "m_mul_m" | "m_eq" => 32,
        _ => return None,
    })
}

pub fn eval(op: &str, a: &[f32]) -> Option<Vec<f32>> {
    Some(match op {
        "v_slerp" => {
            use rsf_unity::unity::native_vec::{slerp_unclamped_v, slerp_v};
            [vs(slerp_v(v(a), v(&a[3..]), a[6])), vs(slerp_unclamped_v(v(a), v(&a[3..]), a[6]))].concat()
        }
        "v_lerp" => [vs(unity::lerp_v(v(a), v(&a[3..]), a[6])), vs(unity::lerp_unclamped_v(v(a), v(&a[3..]), a[6]))].concat(),
        "f_lerp_unclamped" => vec![mathf::lerp_unclamped(a[0], a[1], a[2])],
        "clamp_magnitude" => vs(unity::clamp_magnitude(v(a), a[3])),
        "project_on_plane" => vs(unity::project_on_plane(v(a), v(&a[3..]))),
        "distance_2d" => vec![unity::distance_2d(v(a), v(&a[3..]))],
        "v2_reflect" => {
            let (x, y) = unity::reflect_2((a[0], a[1]), (a[2], a[3]));
            vec![x, y]
        }
        "perlin" => vec![perlin::perlin_noise(a[0], a[1])],
        "smooth_step" => vec![mathf::smooth_step(a[0], a[1], a[2])],
        "q_rotate_towards" => qs(unity::rotate_towards(q(a), q(&a[4..]), a[8])),
        "q_unclamped" => [qs(unity::slerp_unclamped(q(a), q(&a[4..]), a[8])), qs(unity::lerp_unclamped(q(a), q(&a[4..]), a[8]))].concat(),
        "t_rotate" => {
            let root = transform::local(Vec3::ZERO, q(a));
            let chain = [root, transform::local(Vec3::ZERO, q(&a[4..]))];
            let (axis, deg) = (v(&a[8..]), a[11]);
            let r = |c: &[transform::Local], s| transform::rotate(c, axis, deg, s);
            use transform::Space::{Local, World};
            [qs(r(&chain[..1], Local)), qs(r(&chain[..1], World)), qs(r(&chain, Local)), qs(r(&chain, World))].concat()
        }
        "m_trs" => with_rotation(&matrix::trs(v(a), q(&a[3..]), v(&a[7..]))),
        "m_mul_m" => with_rotation(&matrix::mul(&m(a), &m(&a[16..]))),
        "v_smooth_damp" => {
            let mut vel = v(&a[6..]);
            let r = unity::vec::smooth_damp_v(v(a), v(&a[3..]), &mut vel, a[9], a[10], a[11]);
            [vs(r), vs(vel)].concat()
        }
        "m_eq" => vec![if matrix::eq(&m(a), &m(&a[16..])) { 1.0 } else { 0.0 }],
        "m_multiply_point" => vs(matrix::multiply_point(&m(a), v(&a[16..]))),
        "m_mul_v4" => matrix::mul_v4(&m(a), rsf_unity::unity::color::vec4(a[16], a[17], a[18], a[19])).to_array().to_vec(),
        "bounds_transform" => {
            let b = matrix::bounds_transform(Bounds { center: v(a), extents: v(&a[3..]) }, &m(&a[6..]));
            [vs(b.center), vs(b.extents)].concat()
        }
        _ => return None,
    })
}

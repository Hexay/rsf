//! rsf-unity's managed Mathf/Vector2/Vector3/Quaternion/Mathx/Vector3Ex ports against vanilla's
//! own (fuzz only; the native halves they reach are routed to rsf-unity, icalls.rs).

use rsf_unity::unity::{self, builtins as b, vec as uv, vector2 as v2};
use rsf_unity::{mathf as m, rot, seed};

use crate::cases::{CORE, Case, sig};
use crate::codec::{In, Out};
use crate::inputs;

type P = fn(&[u32]) -> Vec<u32>;

fn mf(name: &'static str, method: &'static str, s: &'static str, port: P) -> Case {
    sig(name, CORE, "UnityEngine.Mathf", method, s, port)
}

fn v3(name: &'static str, method: &'static str, s: &'static str, port: P) -> Case {
    sig(name, CORE, "UnityEngine.Vector3", method, s, port)
}

fn v2c(name: &'static str, method: &'static str, s: &'static str, port: P) -> Case {
    sig(name, CORE, "UnityEngine.Vector2", method, s, port)
}

fn qc(name: &'static str, method: &'static str, s: &'static str, port: P) -> Case {
    sig(name, CORE, "UnityEngine.Quaternion", method, s, port)
}

macro_rules! p {
    ($f:expr; $($a:ident),*) => { |i| { let mut a = In(i); $f($(a.$a()),*).out() } };
}

pub fn all() -> Vec<Case> {
    vec![
        mf("clamp01", "Clamp01(single)", "f>f", p!(m::clamp01; f)),
        mf("floor_to_int", "FloorToInt(single)", "f>i", p!(m::floor_to_int; f)),
        mf("cos", "Cos(single)", "f>f", p!(m::cos; f)),
        mf("sin", "Sin(single)", "f>f", p!(m::sin; f)),
        mf("tan", "Tan(single)", "f>f", p!(m::tan; f)),
        mf("asin", "Asin(single)", "f>f", p!(m::asin; f)),
        mf("acos", "Acos(single)", "f>f", p!(m::acos; f)),
        mf("atan", "Atan(single)", "f>f", p!(m::atan; f)),
        mf("atan2", "Atan2(single,single)", "ff>f", p!(m::atan2; f, f)),
        mf("exp", "Exp(single)", "f>f", p!(m::exp; f)),
        mf("ln", "Log(single)", "f>f", p!(m::ln; f)),
        mf("sqrt", "Sqrt(single)", "f>f", p!(m::sqrt; f)),
        mf("floor", "Floor(single)", "f>f", p!(m::floor; f)),
        mf("ceil", "Ceil(single)", "f>f", p!(m::ceil; f)),
        mf("abs_i", "Abs(int)", "i>i", p!(m::abs_i; i)),
        mf("abs", "Abs(single)", "f>f", p!(m::abs; f)),
        mf("sign", "Sign(single)", "f>f", p!(m::sign; f)),
        mf("pow", "Pow(single,single)", "ff>f", p!(m::pow; f, f)),
        mf("max", "Max(single,single)", "ff>f", p!(m::max; f, f)),
        mf("min", "Min(single,single)", "ff>f", p!(m::min; f, f)),
        mf("max_int", "Max(int,int)", "ii>i", p!(m::max_int; i, i)),
        mf("min_int", "Min(int,int)", "ii>i", p!(m::min_int; i, i)),
        mf("clamp", "Clamp(single,single,single)", "fff>f", p!(m::clamp; f, f, f)),
        mf("clamp_int", "Clamp(int,int,int)", "iii>i", p!(m::clamp_int; i, i, i)),
        mf("lerp", "Lerp(single,single,single)", "fff>f", p!(m::lerp; f, f, f)),
        mf("lerp_exact", "Lerp(single,single,single)", "fff>f", p!(m::lerp_exact; f, f, f)),
        mf("lerp_unclamped", "LerpUnclamped(single,single,single)", "fff>f", p!(m::lerp_unclamped; f, f, f)),
        mf("inverse_lerp", "InverseLerp(single,single,single)", "fff>f", p!(m::inverse_lerp; f, f, f)),
        mf("inverse_lerp_exact", "InverseLerp(single,single,single)", "fff>f", p!(m::inverse_lerp_exact; f, f, f)),
        mf("lerp_angle", "LerpAngle(single,single,single)", "fff>f", p!(m::lerp_angle; f, f, f)),
        mf("move_towards", "MoveTowards(single,single,single)", "fff>f", p!(m::move_towards; f, f, f)),
        mf("approximately", "Approximately(single,single)", "ff>b", p!(m::approximately; f, f)),
        mf("smooth_damp", "SmoothDamp(single,single,single&,single,single,single)", "ffffff>ff", |i| {
            let mut a = In(i);
            let (cur, target, mut vel, st, ms, dt) = (a.f(), a.f(), a.f(), a.f(), a.f(), a.f());
            let r = m::smooth_damp(cur, target, &mut vel, st, ms, dt);
            (r, vel).out()
        }),
        v3("v_magnitude", "get_magnitude", "V>f", p!(unity::magnitude; v)),
        v3("v_sqr_magnitude", "SqrMagnitude(Vector3)", "v>f", p!(unity::sqr_magnitude; v)),
        v3("v_normalized", "get_normalized", "V>v", p!(unity::normalized_v; v)),
        v3("v_dot", "Dot(Vector3,Vector3)", "vv>f", p!(unity::dot_v; v, v)),
        v3("v_angle", "Angle(Vector3,Vector3)", "vv>f", p!(unity::angle_v; v, v)),
        v3("v_signed_angle", "SignedAngle(Vector3,Vector3,Vector3)", "vvv>f", p!(unity::signed_angle_v; v, v, v)),
        v3("v_cross", "Cross(Vector3,Vector3)", "vv>v", p!(unity::cross_v; v, v)),
        v3("v_add", "op_Addition(Vector3,Vector3)", "vv>v", p!(unity::add_v; v, v)),
        v3("v_sub", "op_Subtraction(Vector3,Vector3)", "vv>v", p!(unity::sub_v; v, v)),
        v3("v_scale", "op_Multiply(Vector3,single)", "vf>v", p!(unity::scale_v; v, f)),
        v3("v_scale_f", "op_Multiply(single,Vector3)", "fv>v", p!(b::scale_fv; f, v)),
        v3("v_div", "op_Division(Vector3,single)", "vf>v", p!(unity::div_v; v, f)),
        v3("v_neg", "op_UnaryNegation(Vector3)", "v>v", p!(b::neg_v; v)),
        v3("v_eq", "op_Equality(Vector3,Vector3)", "vv>b", p!(unity::eq_v; v, v)),
        v3("v_ne", "op_Inequality(Vector3,Vector3)", "vv>b", p!(b::ne_v; v, v)),
        v3("v_equals", "Equals(Vector3)", "Vv>b", p!(unity::equals_v; v, v)),
        v3("v_distance", "Distance(Vector3,Vector3)", "vv>f", p!(unity::distance_v; v, v)),
        v3("v_move_towards", "MoveTowards(Vector3,Vector3,single)", "vvf>v", p!(unity::move_towards_v; v, v, f)),
        v3("v_lerp", "Lerp(Vector3,Vector3,single)", "vvf>v", p!(uv::lerp_v; v, v, f)),
        v3("v_lerp_unclamped", "LerpUnclamped(Vector3,Vector3,single)", "vvf>v", p!(uv::lerp_unclamped_v; v, v, f)),
        v3("v_clamp_magnitude", "ClampMagnitude(Vector3,single)", "vf>v", p!(uv::clamp_magnitude; v, f)),
        v3("v_project", "Project(Vector3,Vector3)", "vv>v", p!(uv::project; v, v)),
        v3("v_project_on_plane", "ProjectOnPlane(Vector3,Vector3)", "vv>v", p!(uv::project_on_plane; v, v)),
        v3("v_scale_vv", "Scale(Vector3,Vector3)", "vv>v", p!(b::scale_vv; v, v)),
        v3("v_min", "Min(Vector3,Vector3)", "vv>v", p!(b::min_v; v, v)),
        v3("v_max", "Max(Vector3,Vector3)", "vv>v", p!(b::max_v; v, v)),
        v3("v_smooth_damp", "SmoothDamp(Vector3,Vector3,Vector3&,single,single,single)", "vvvfff>vv", |i| {
            let mut a = In(i);
            let (cur, target, mut vel, st, ms, dt) = (a.v(), a.v(), a.v(), a.f(), a.f(), a.f());
            let r = uv::smooth_damp_v(cur, target, &mut vel, st, ms, dt);
            (r, vel).out()
        }),
        Case {
            this_struct: 4,
            this_out: true,
            out: 4,
            ..sig("plane3", CORE, "UnityEngine.Plane", ".ctor(Vector3,Vector3,Vector3)", "Qvvv>", |i| {
                let mut a = In(i);
                let _this = (a.f(), a.f(), a.f(), a.f());
                unity::plane3(a.v(), a.v(), a.v()).out()
            })
        },
        v2c("v2_add", "op_Addition(Vector2,Vector2)", "ww>w", p!(v2::add2; w, w)),
        v2c("v2_sub", "op_Subtraction(Vector2,Vector2)", "ww>w", p!(v2::sub2; w, w)),
        v2c("v2_mul", "op_Multiply(Vector2,Vector2)", "ww>w", p!(v2::mul2; w, w)),
        v2c("v2_div", "op_Division(Vector2,Vector2)", "ww>w", p!(v2::div2; w, w)),
        v2c("v2_scale", "op_Multiply(Vector2,single)", "wf>w", p!(v2::scale2; w, f)),
        v2c("v2_scale_f", "op_Multiply(single,Vector2)", "fw>w", p!(v2::scale2_f; f, w)),
        v2c("v2_div_f", "op_Division(Vector2,single)", "wf>w", p!(v2::div2_f; w, f)),
        v2c("v2_neg", "op_UnaryNegation(Vector2)", "w>w", p!(v2::neg2; w)),
        v2c("v2_eq", "op_Equality(Vector2,Vector2)", "ww>b", p!(v2::eq2; w, w)),
        v2c("v2_ne", "op_Inequality(Vector2,Vector2)", "ww>b", p!(v2::ne2; w, w)),
        v2c("v2_dot", "Dot(Vector2,Vector2)", "ww>f", p!(v2::dot2; w, w)),
        v2c("v2_sqr_magnitude", "SqrMagnitude(Vector2)", "w>f", p!(v2::sqr_magnitude2; w)),
        v2c("v2_magnitude", "get_magnitude", "W>f", p!(v2::magnitude2; w)),
        v2c("v2_distance", "Distance(Vector2,Vector2)", "ww>f", p!(v2::distance2; w, w)),
        v2c("v2_normalized", "get_normalized", "W>w", p!(v2::normalized2; w)),
        v2c("v2_normalized_xy", "get_normalized", "W>w", |i| {
            let mut a = In(i);
            let (x, y) = unity::normalized_2(a.f(), a.f());
            (x, y).out()
        }),
        v2c("v2_lerp", "Lerp(Vector2,Vector2,single)", "wwf>w", p!(v2::lerp2; w, w, f)),
        v2c("v2_lerp_unclamped", "LerpUnclamped(Vector2,Vector2,single)", "wwf>w", p!(v2::lerp_unclamped2; w, w, f)),
        v2c("v2_scale_v", "Scale(Vector2,Vector2)", "ww>w", p!(v2::scale2_v; w, w)),
        v2c("v2_min", "Min(Vector2,Vector2)", "ww>w", p!(v2::min2; w, w)),
        v2c("v2_max", "Max(Vector2,Vector2)", "ww>w", p!(v2::max2; w, w)),
        v2c("v2_reflect", "Reflect(Vector2,Vector2)", "ww>w", |i| {
            let mut a = In(i);
            let (d, n) = ((a.f(), a.f()), (a.f(), a.f()));
            let r = uv::reflect_2(d, n);
            (r.0, r.1).out()
        }),
        qc("q_dot", "Dot(Quaternion,Quaternion)", "qq>f", p!(unity::dot; q, q)),
        qc("q_eq", "op_Equality(Quaternion,Quaternion)", "qq>b", p!(unity::eq; q, q)),
        qc("q_mul", "op_Multiply(Quaternion,Quaternion)", "qq>q", p!(unity::mul; q, q)),
        qc("q_rotate", "op_Multiply(Quaternion,Vector3)", "qv>v", p!(unity::rotate; q, v)),
        qc("q_angle", "Angle(Quaternion,Quaternion)", "qq>f", p!(unity::angle; q, q)),
        qc("q_rotate_towards", "RotateTowards(Quaternion,Quaternion,single)", "qqf>q", p!(unity::rotate_towards; q, q, f)),
        qc("q_normalized", "get_normalized", "Q>q", p!(unity::normalized; q)),
        qc("q_euler", "Euler(Vector3)", "v>q", p!(unity::euler; v)),
        qc("q_euler3", "Euler(single,single,single)", "fff>q", p!(b::euler3; f, f, f)),
        qc("q_look_rotation_fwd", "LookRotation(Vector3)", "v>q", p!(b::look_rotation_fwd; v)),
        sig("mathx_lerp", "Rust.Global", "Mathx", "Lerp(Quaternion,Quaternion,single,single)", "qqff>q", p!(unity::mathx_lerp; q, q, f, f)),
        sig("mathx_lerp_v", "Rust.Global", "Mathx", "Lerp(Vector3,Vector3,single,single)", "vvff>v", p!(unity::mathx_lerp_v; v, v, f, f)),
        sig("seed_ex_seed", "Rust.Global", "SeedEx", "Seed(Vector3,uint)", "vi>i", |i| {
            let mut a = In(i);
            (seed::position(a.v(), a.i() as u32) as i32).out()
        }),
        sig("seed_value", "Rust.Global", "SeedRandom", "Value(uint)", "i>f", |i| seed::value(&mut (In(i).i() as u32)).out()),
        sig("seed_range", "Rust.Global", "SeedRandom", "Range(uint,single,single)", "iff>f", |i| {
            let mut a = In(i);
            let mut s = a.i() as u32;
            seed::range(&mut s, a.f(), a.f()).out()
        }),
        sig("magnitude_xz", "Rust.Global", "UnityEngine.Vector3Ex", "MagnitudeXZ(Vector3)", "v>f", p!(uv::magnitude_xz; v)),
        sig("distance_2d", "Rust.Global", "UnityEngine.Vector3Ex", "Distance2D(Vector3,Vector3)", "vv>f", p!(uv::distance_2d; v, v)),
        sig("direction_2d", "Rust.Global", "UnityEngine.Vector3Ex", "Direction2D(Vector3,Vector3)", "vv>v", p!(rot::direction_2d; v, v)),
        Case {
            input: |r| [inputs::code('v', r), vec![0; 3]].concat(),
            codes: "",
            ..sig("look_rotation_normal", "Assembly-CSharp", "UnityEngine.QuaternionEx", "LookRotationNormal(Vector3,Vector3)", "vv>q", |i| {
                rot::look_rotation_normal(In(i).v()).out()
            })
        },
    ]
}

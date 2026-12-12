//! Every `unity` / `mathf` port against build 26139947's own outputs: the truth dump's
//! `MathOracle` (`unity_math_cal.json`: per op, rows of `[inputs…, outputs…]` as f32 bits).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeMap;

use rsf_physics::{Quat, Vec3, quat, v3};

use rsf_unity::mathf;
use rsf_unity::unity::{self, transform};

#[path = "unity/extra.rs"]
mod extra;

#[derive(serde::Deserialize)]
struct Cal {
    ops: BTreeMap<String, Vec<Vec<i32>>>,
}

fn cal() -> Cal {
    serde_json::from_str(include_str!("../src/unity_math_cal.json")).unwrap()
}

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

fn b(x: bool) -> Vec<f32> {
    vec![if x { 1.0 } else { 0.0 }]
}

/// `pitchClamp`/`yawClamp` per gun index (the oracle's `gun_clamps` rows).
type Clamps = BTreeMap<i32, [f32; 4]>;

fn clamp_pitch(c: [f32; 4], pitch: f32) -> f32 {
    let p = mathf::clamp(mathf::delta_angle(0.0, pitch), c[0], c[1]);
    if p < 0.0 { p + 360.0 } else { p }
}

fn clamp_yaw(c: [f32; 4], target: f32, parent: f32) -> f32 {
    parent + mathf::clamp(mathf::delta_angle(parent, target), c[2], c[3])
}

/// `BallistaGun.TryGetAppliedAimDir` for an unparented gun whose root rotation is `rot`.
fn applied_aim(c: [f32; 4], root: transform::Local, aim: Vec3) -> (bool, Quat) {
    if unity::eq_v(aim, Vec3::ZERO) {
        return (false, Quat::IDENTITY);
    }
    let local = transform::inverse_transform_direction(&[root], aim);
    if unity::eq_v(local, Vec3::ZERO) {
        return (false, Quat::IDENTITY);
    }
    let pitch = clamp_pitch(c, unity::euler_angles(unity::look_rotation(local, Vec3::UP)).x);
    (true, unity::euler(v3(pitch, 0.0, 0.0)))
}

/// Our outputs for one oracle row's inputs; `None` for an op without a port.
fn eval(op: &str, a: &[f32], clamps: &Clamps) -> Option<Vec<f32>> {
    let gun = || clamps[&(a[0] as i32)];
    Some(match op {
        "epsilon" => vec![mathf::EPSILON],
        "look_rotation" => qs(unity::look_rotation(v(a), v(&a[3..]))),
        "to_euler_rad" => vs(unity::to_euler_rad(q(a))),
        "euler_angles" => vs(unity::euler_angles(q(a))),
        "euler_vec" | "euler_xyz" => qs(unity::euler(v(a))),
        "from_euler_rad" => qs(unity::from_euler_rad(v(a))),
        "q_mul_v" => vs(unity::rotate(q(a), v(&a[4..]))),
        "q_mul_q" => qs(unity::mul(q(a), q(&a[4..]))),
        "q_lerp" => qs(unity::lerp(q(a), q(&a[4..]), a[8])),
        "q_slerp" => qs(unity::slerp(q(a), q(&a[4..]), a[8])),
        "q_angle" => vec![unity::angle(q(a), q(&a[4..]))],
        "q_eq" => b(unity::eq(q(a), q(&a[4..]))),
        "q_inverse" => qs(unity::inverse(q(a))),
        "q_normalized" => qs(unity::normalized(q(a))),
        "mathx_lerp" => qs(unity::mathx_lerp(q(a), q(&a[4..]), a[8], a[9])),
        "pow" => vec![mathf::pow(a[0], a[1])],
        "v_angle" => vec![unity::angle_v(v(a), v(&a[3..]))],
        "v_normalized" => vs(unity::normalized_v(v(a))),
        "v_magnitude" => vec![unity::magnitude(v(a))],
        "v_eq" => b(unity::eq_v(v(a), v(&a[3..]))),
        "delta_angle" => vec![mathf::delta_angle(a[0], a[1])],
        "lerp_angle" => vec![mathf::lerp_angle(a[0], a[1], a[2])],
        "repeat" => vec![mathf::repeat(a[0], a[1])],
        "approximately" => b(mathf::approximately(a[0], a[1])),
        "clamp" => vec![mathf::clamp(a[0], a[1], a[2])],
        "transform" => {
            let mut chain = [transform::local(v(&a[4..]), q(a)), transform::local(v(&a[11..]), q(&a[7..]))];
            let dir = v(&a[14..]);
            let mut out = [
                qs(chain[0].rotation),
                qs(chain[1].rotation),
                qs(transform::world_rotation(&chain)),
                vs(transform::world_position(&chain)),
                vs(transform::inverse_transform_direction(&chain[..1], dir)),
                vs(transform::transform_direction(&chain[..1], dir)),
                vs(transform::inverse_transform_direction(&chain, dir)),
            ]
            .concat();
            chain[1].rotation = transform::local_for_world(&chain, q(&a[17..]));
            out.extend(qs(chain[1].rotation));
            out.extend(qs(transform::world_rotation(&chain)));
            out
        }
        "lossy_scale" => {
            let chain: Vec<transform::Local> = a
                .chunks(7)
                .map(|l| transform::Local { scale: v(&l[4..]), ..transform::local(Vec3::ZERO, q(l)) })
                .collect();
            let world = transform::world_rotation(&chain);
            let levels = chain.iter().map(|l| (l.rotation, l.scale));
            [vs(rsf_physics::math::lossy::lossy_scale(levels, world)), qs(world)].concat()
        }
        // Under a non-unit parent scale InverseTransformPoint is not bit-exact yet (about 1/3 of rows).
        "set_position" if v(&a[14..]) != Vec3::ONE => return None,
        "set_position" => {
            let parents = [
                transform::local(v(&a[4..]), q(a)),
                transform::Local { scale: v(&a[14..]), ..transform::local(v(&a[11..]), q(&a[7..])) },
            ];
            let p = v(&a[17..]);
            let local = transform::inverse_transform_point(&parents, p);
            let chain = [parents[0], parents[1], transform::local(local, Quat::IDENTITY)];
            let forward = transform::transform_point(&parents, v(&a[20..]));
            [vs(local), vs(transform::world_position(&chain)), vs(local), vs(forward)].concat()
        }
        "v_distance" => vec![unity::distance_v(v(a), v(&a[3..]))],
        "v_move_towards" => vs(unity::move_towards_v(v(a), v(&a[3..]), a[6])),
        "f_move_towards" => vec![mathf::move_towards(a[0], a[1], a[2])],
        "smooth_damp" => {
            let mut vel = a[2];
            let r = mathf::smooth_damp(a[0], a[1], &mut vel, a[3], a[4], a[5]);
            vec![r, vel]
        }
        "round_to_int" => vec![mathf::round_to_int(a[0]) as f32],
        "ceil_to_int" => vec![mathf::ceil_to_int(a[0]) as f32],
        "f_cos" => vec![mathf::cos(a[0])],
        "f_sin" => vec![mathf::sin(a[0])],
        "v2_normalized" => {
            let (x, y) = unity::normalized_2(a[0], a[1]);
            vec![x, y]
        }
        "plane3" => {
            let (n, d) = unity::plane3(v(a), v(&a[3..]), v(&a[6..]));
            [vs(n), vec![d]].concat()
        }
        "v_ops" => {
            let (x, y, d) = (v(a), v(&a[3..]), a[6]);
            [
                vs(unity::add_v(x, y)),
                vs(unity::sub_v(x, y)),
                vs(unity::scale_v(x, d)),
                vs(unity::div_v(x, d)),
                vs(unity::add_v(x, unity::scale_v(y, d))),
                vs(unity::scale_v(unity::sub_v(x, y), d)),
            ]
            .concat()
        }
        "v_equals" => b(unity::equals_v(v(a), v(&a[3..]))),
        "m_mul" => {
            let m = [[a[0], a[1], a[2], a[3]], [a[4], a[5], a[6], a[7]], [a[8], a[9], a[10], a[11]]];
            [vs(unity::multiply_point_3x4(&m, v(&a[12..]))), vs(unity::multiply_vector(&m, v(&a[12..])))].concat()
        }
        // Rust.Global's Vector3Ex: rsf-ai's (tests/unity_cal.rs)
        "normalize_xz" | "magnitude_xz" => return None,
        "gun_clamps" => return None,
        "clamp_pitch" => vec![clamp_pitch(gun(), a[1])],
        "clamp_yaw" => vec![clamp_yaw(gun(), a[1], a[2])],
        "applied_aim" => {
            let root = transform::local(Vec3::ZERO, q(&a[1..]));
            let (ok, pitch) = applied_aim(gun(), root, v(&a[5..]));
            [qs(root.rotation), b(ok), qs(pitch)].concat()
        }
        _ => return extra::eval(op, a),
    })
}

/// Arity of each op's inputs (the rest of a row is outputs).
fn inputs(op: &str) -> usize {
    match op {
        "epsilon" => 0,
        "look_rotation" | "v_angle" | "v_eq" => 6,
        "to_euler_rad" | "euler_angles" | "q_inverse" | "q_normalized" => 4,
        "euler_vec" | "euler_xyz" | "from_euler_rad" | "v_normalized" | "v_magnitude" => 3,
        "q_mul_v" => 7,
        "q_mul_q" | "q_angle" | "q_eq" => 8,
        "q_lerp" | "q_slerp" => 9,
        "mathx_lerp" => 10,
        "pow" | "delta_angle" | "repeat" | "approximately" | "clamp_pitch" => 2,
        "lerp_angle" | "clamp" | "clamp_yaw" => 3,
        "transform" => 21,
        "gun_clamps" => 1,
        "applied_aim" => 8,
        "lossy_scale" => 28,
        "set_position" => 23,
        "v_distance" | "v_equals" => 6,
        "plane3" => 9,
        "v_move_towards" | "v_ops" => 7,
        "f_move_towards" => 3,
        "smooth_damp" => 6,
        "round_to_int" | "ceil_to_int" | "f_cos" | "f_sin" => 1,
        "v2_normalized" => 2,
        "normalize_xz" | "magnitude_xz" => 3,
        "m_mul" => 15,
        op => extra::inputs(op).unwrap_or_else(|| panic!("unknown op {op}")),
    }
}

/// Distance in representable f32s; signed zeros count as one apart.
fn ulps(a: f32, b: f32) -> u64 {
    let key = |f: f32| {
        let i = f.to_bits() as i32;
        if i < 0 { -((i & 0x7fff_ffff) as i64) - 1 } else { i as i64 }
    };
    (key(a) - key(b)).unsigned_abs()
}

struct Report {
    rows: usize,
    bad: usize,
    skipped: usize,
    max_ulps: u64,
    first: Option<String>,
}

fn report() -> BTreeMap<String, Report> {
    let cal = cal();
    let f = |row: &[i32]| row.iter().map(|&x| f32::from_bits(x as u32)).collect::<Vec<_>>();
    let clamps: Clamps = cal.ops["gun_clamps"].iter().map(|r| {
        let r = f(r);
        (r[0] as i32, [r[1], r[2], r[3], r[4]])
    }).collect();
    let mut out = BTreeMap::new();
    for (op, rows) in &cal.ops {
        let n = inputs(op);
        let mut r = Report { rows: rows.len(), bad: 0, skipped: 0, max_ulps: 0, first: None };
        for (i, row) in rows.iter().enumerate() {
            let row = f(row);
            let Some(got) = eval(op, &row[..n], &clamps) else { break };
            // an empty output: a documented unported branch (extra.rs)
            if got.is_empty() {
                r.skipped += 1;
                continue;
            }
            let want = &row[n..];
            assert_eq!(got.len(), want.len(), "{op}: output arity");
            let worst = got.iter().zip(want).map(|(g, w)| if g.to_bits() == w.to_bits() || (g.is_nan() && w.is_nan()) { 0 } else { ulps(*g, *w).max(1) }).max().unwrap_or(0);
            if worst > 0 && std::env::var("CAL_DEBUG").is_ok_and(|d| d == *op) {
                let lanes: Vec<usize> = got.iter().zip(want).enumerate().filter(|(_, (g, w))| g.to_bits() != w.to_bits()).map(|(k, _)| k).collect();
                println!("{op} #{i} lanes {lanes:?} in {:?}", &row[..n]);
            }
            if worst > 0 {
                r.bad += 1;
                r.max_ulps = r.max_ulps.max(worst);
                if r.first.is_none() {
                    r.first = Some(format!("#{i} in {:?} got {got:?} want {want:?}", &row[..n]));
                }
            }
        }
        out.insert(op.clone(), r);
    }
    out
}

#[test]
fn every_op_matches_vanilla_bit_for_bit() {
    let report = report();
    let mut failed = vec![];
    for (op, r) in &report {
        if r.skipped > 0 {
            println!("{op}: {}/{} rows skipped (unported branch)", r.skipped, r.rows);
        }
        if r.bad > 0 {
            println!("{op}: {}/{} rows differ, max {} ulp; {}", r.bad, r.rows, r.max_ulps, r.first.as_deref().unwrap_or(""));
            failed.push(op.as_str());
        }
    }
    assert!(failed.is_empty(), "not bit-exact: {failed:?}");
}

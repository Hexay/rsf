//! The fns under test: vanilla's method, our port, its recorded rows and its fuzz inputs. All
//! values are 32-bit words (f32 bits, i32), so one table drives oracle, port and rows alike.

use rsf_physics::{quat, v3};
use rsf_unity::{mathf, rot, unity};

use crate::inputs::{self, Rng};
use crate::rows::Rows;

pub struct Case {
    pub name: &'static str,
    pub assembly: &'static str,
    pub class: &'static str,
    /// Mono method description: `Repeat(single,single)`, `get_eulerAngles`.
    pub method: &'static str,
    /// Leading input words that are `this`: instance fields set on one shared object, or (`this_struct`) the struct itself.
    pub fields: &'static [(&'static str, usize)],
    pub this_struct: usize,
    /// Words per parameter, after the `this` words.
    pub args: &'static [usize],
    pub out: usize,
    pub input: fn(&mut Rng) -> Vec<u32>,
    pub port: fn(&[u32]) -> Vec<u32>,
    pub rows: Rows,
}

fn f(w: u32) -> f32 {
    f32::from_bits(w)
}

fn w(x: f32) -> u32 {
    x.to_bits()
}

fn n<const N: usize>(r: &mut Rng) -> Vec<u32> {
    (0..N).map(|_| inputs::f32_any(r)).collect()
}

fn clamp_pitch(i: &[u32]) -> Vec<u32> {
    // Same statements as rsf-server vehicle/ballista/aim.rs clamp_pitch (which needs a World).
    let p = mathf::clamp(mathf::delta_angle(0.0, f(i[2])), f(i[0]), f(i[1]));
    vec![w(if p < 0.0 { p + 360.0 } else { p })]
}

fn clamp_yaw(i: &[u32]) -> Vec<u32> {
    let (target, parent) = (f(i[2]), f(i[3]));
    vec![w(parent + mathf::clamp(mathf::delta_angle(parent, target), f(i[0]), f(i[1])))]
}

fn forced_up(i: &[u32]) -> Vec<u32> {
    let q = rot::look_rotation_forced_up(v3(f(i[0]), f(i[1]), f(i[2])), v3(f(i[3]), f(i[4]), f(i[5])));
    vec![w(q.x), w(q.y), w(q.z), w(q.w)]
}

fn euler_angles(i: &[u32]) -> Vec<u32> {
    let e = unity::euler_angles(quat(f(i[0]), f(i[1]), f(i[2]), f(i[3])));
    vec![w(e.x), w(e.y), w(e.z)]
}

const MATHF: &str = "UnityEngine.Mathf";
const CORE: &str = "UnityEngine.CoreModule";

const fn case(name: &'static str, method: &'static str, args: &'static [usize]) -> Case {
    Case {
        name,
        assembly: CORE,
        class: MATHF,
        method,
        fields: &[],
        this_struct: 0,
        args,
        out: 1,
        input: n::<1>,
        port: |_| Vec::new(),
        rows: Rows::None,
    }
}

pub fn all() -> Vec<Case> {
    vec![
        Case {
            input:n::<2>,
            port: |i| vec![w(mathf::repeat(f(i[0]), f(i[1])))],
            rows: Rows::Oracle("mathf-repeat"),
            ..case("repeat", "Repeat(single,single)", &[1, 1])
        },
        Case {
            input:inputs::angles::<2>,
            port: |i| vec![w(mathf::delta_angle(f(i[0]), f(i[1])))],
            rows: Rows::Oracle("mathf-delta-angle"),
            ..case("delta_angle", "DeltaAngle(single,single)", &[1, 1])
        },
        Case {
            input:n::<3>,
            port: |i| vec![w(mathf::smooth_step(f(i[0]), f(i[1]), f(i[2])))],
            rows: Rows::Oracle("mathf-smooth-step"),
            ..case("smooth_step", "SmoothStep(single,single,single)", &[1, 1, 1])
        },
        Case {
            input:inputs::near_ints,
            port: |i| vec![mathf::round_to_int(f(i[0])) as u32],
            rows: Rows::Oracle("mathf-round-to-int"),
            ..case("round_to_int", "RoundToInt(single)", &[1])
        },
        Case {
            input:inputs::near_ints,
            port: |i| vec![mathf::ceil_to_int(f(i[0])) as u32],
            rows: Rows::Oracle("mathf-ceil-to-int"),
            ..case("ceil_to_int", "CeilToInt(single)", &[1])
        },
        Case {
            assembly: "Assembly-CSharp",
            class: "UnityEngine.QuaternionEx",
            out: 4,
            input:inputs::vec_pair,
            port: forced_up,
            rows: Rows::Oracle("quaternionex-look-rotation-forced-up"),
            ..case("look_rotation_forced_up", "LookRotationForcedUp(Vector3,Vector3)", &[3, 3])
        },
        Case {
            class: "UnityEngine.Quaternion",
            this_struct: 4,
            out: 3,
            input:inputs::quat,
            port: euler_angles,
            rows: Rows::Cal("euler_angles", 4),
            ..case("euler_angles", "get_eulerAngles", &[])
        },
        Case {
            assembly: "Assembly-CSharp",
            class: "BallistaGun",
            fields: &[("pitchClamp", 2)],
            input:inputs::clamp_angles::<1>,
            port: clamp_pitch,
            rows: Rows::Gun("clamp_pitch", 0),
            ..case("clamp_pitch", "ClampPitch(single)", &[1])
        },
        Case {
            assembly: "Assembly-CSharp",
            class: "BallistaGun",
            fields: &[("yawClamp", 2)],
            input:inputs::clamp_angles::<2>,
            port: clamp_yaw,
            rows: Rows::Gun("clamp_yaw", 2),
            ..case("clamp_yaw", "ClampYaw(single,single)", &[1, 1])
        },
        // Entity reach: a BaseEntity subclass's static ctors under these icalls. The port restates
        // rsf-io gates.rs get_passthrough_amount's Kind::Or arm (it needs an Io graph).
        Case {
            assembly: "Assembly-CSharp",
            class: "ORSwitch",
            fields: &[("input1Amount", 1), ("input2Amount", 1)],
            input: |r| vec![inputs::int(r), inputs::int(r), inputs::int(r)],
            port: |i| vec![(i[0] as i32).max(i[1] as i32).max(0) as u32],
            ..case("or_switch_passthrough", "GetPassthroughAmount(int)", &[1])
        },
    ]
}

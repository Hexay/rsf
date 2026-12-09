//! The fns under test: vanilla's method, our port, its recorded rows and its fuzz inputs. All
//! values are 32-bit words (f32 bits, i32), so one table drives oracle, port and rows alike.
//! Most cases are built from a signature string ([`sig`]); unity_cases.rs holds the bulk.

use rsf_unity::{mathf, rot, unity};

use crate::codec::{In, Out};
use crate::inputs::{self, Rng};
use crate::rows::Rows;

pub struct Case {
    pub name: &'static str,
    pub assembly: &'static str,
    pub class: &'static str,
    /// Mono method description: `Repeat(single,single)`, `get_eulerAngles`, `SmoothDamp(single,single,single&,…)`.
    pub method: &'static str,
    /// Leading input words that are `this`: instance fields set on one shared object, or (`this_struct`) the struct itself.
    pub fields: &'static [(&'static str, usize)],
    pub this_struct: usize,
    /// The struct `this` after the call is appended to the outputs (constructors, mutators).
    pub this_out: bool,
    /// Words per parameter, after the `this` words.
    pub args: Vec<usize>,
    /// Output words: return value, then byref args, then `this` (`this_out`).
    pub out: usize,
    pub input: fn(&mut Rng) -> Vec<u32>,
    /// Input codes for signature-built cases (used instead of `input` when non-empty).
    pub codes: &'static str,
    pub port: fn(&[u32]) -> Vec<u32>,
    pub rows: Rows,
}

impl Case {
    pub fn inputs(&self, r: &mut Rng) -> Vec<u32> {
        if self.codes.is_empty() { (self.input)(r) } else { self.codes.chars().flat_map(|c| inputs::code(c, r)).collect() }
    }
}

fn width(c: char) -> usize {
    match c.to_ascii_lowercase() {
        'v' => 3,
        'q' => 4,
        'w' => 2,
        _ => 1,
    }
}

pub const CORE: &str = "UnityEngine.CoreModule";

/// A case from `"<args>><outs>"`: codes f (f32), i (i32), b (bool), v (Vector3), q (Quaternion),
/// w (Vector2); an uppercase first code is a struct `this`. E.g. `"Vf>f"` = an instance method of
/// Vector3 taking a float, returning a float.
pub fn sig(name: &'static str, assembly: &'static str, class: &'static str, method: &'static str, s: &'static str, port: fn(&[u32]) -> Vec<u32>) -> Case {
    let (ins, outs) = s.split_once('>').unwrap_or((s, ""));
    let this_struct = ins.chars().next().filter(char::is_ascii_uppercase).map_or(0, width);
    let args = ins.chars().skip(usize::from(this_struct > 0)).map(width).collect();
    Case {
        name,
        assembly,
        class,
        method,
        fields: &[],
        this_struct,
        this_out: false,
        args,
        out: outs.chars().map(width).sum(),
        input: |_| Vec::new(),
        codes: ins,
        port,
        rows: Rows::None,
    }
}

fn mathf(name: &'static str, method: &'static str, s: &'static str, port: fn(&[u32]) -> Vec<u32>, rows: Rows) -> Case {
    Case { rows, ..sig(name, CORE, "UnityEngine.Mathf", method, s, port) }
}

fn ballista(name: &'static str, method: &'static str, field: &'static [(&'static str, usize)], s: &'static str, port: fn(&[u32]) -> Vec<u32>, rows: Rows) -> Case {
    Case { fields: field, rows, ..sig(name, "Assembly-CSharp", "BallistaGun", method, s, port) }
}

/// The spike's cases, each with recorded vanilla rows (research/mono-oracle.md).
pub fn recorded() -> Vec<Case> {
    vec![
        mathf("repeat", "Repeat(single,single)", "ff>f", |i| { let mut a = In(i); mathf::repeat(a.f(), a.f()).out() }, Rows::Oracle("mathf-repeat")),
        Case {
            input: inputs::angles::<2>,
            codes: "",
            ..mathf("delta_angle", "DeltaAngle(single,single)", "ff>f", |i| { let mut a = In(i); mathf::delta_angle(a.f(), a.f()).out() }, Rows::Oracle("mathf-delta-angle"))
        },
        mathf("smooth_step", "SmoothStep(single,single,single)", "fff>f", |i| { let mut a = In(i); mathf::smooth_step(a.f(), a.f(), a.f()).out() }, Rows::Oracle("mathf-smooth-step")),
        Case { input: inputs::near_ints, codes: "", ..mathf("round_to_int", "RoundToInt(single)", "f>i", |i| mathf::round_to_int(In(i).f()).out(), Rows::Oracle("mathf-round-to-int")) },
        Case { input: inputs::near_ints, codes: "", ..mathf("ceil_to_int", "CeilToInt(single)", "f>i", |i| mathf::ceil_to_int(In(i).f()).out(), Rows::Oracle("mathf-ceil-to-int")) },
        Case {
            input: inputs::vec_pair,
            codes: "",
            rows: Rows::Oracle("quaternionex-look-rotation-forced-up"),
            ..sig("look_rotation_forced_up", "Assembly-CSharp", "UnityEngine.QuaternionEx", "LookRotationForcedUp(Vector3,Vector3)", "vv>q", |i| {
                let mut a = In(i);
                rot::look_rotation_forced_up(a.v(), a.v()).out()
            })
        },
        Case {
            rows: Rows::Cal("euler_angles", 4),
            ..sig("euler_angles", CORE, "UnityEngine.Quaternion", "get_eulerAngles", "Q>v", |i| unity::euler_angles(In(i).q()).out())
        },
        Case {
            input: inputs::clamp_angles::<1>,
            codes: "",
            ..ballista("clamp_pitch", "ClampPitch(single)", &[("pitchClamp", 2)], "f>f", |i| {
                // Same statements as rsf-server vehicle/ballista/aim.rs clamp_pitch (which needs a World).
                let mut a = In(i);
                let (lo, hi, pitch) = (a.f(), a.f(), a.f());
                let p = mathf::clamp(mathf::delta_angle(0.0, pitch), lo, hi);
                (if p < 0.0 { p + 360.0 } else { p }).out()
            }, Rows::Gun("clamp_pitch", 0))
        },
        Case {
            input: inputs::clamp_angles::<2>,
            codes: "",
            ..ballista("clamp_yaw", "ClampYaw(single,single)", &[("yawClamp", 2)], "ff>f", |i| {
                let mut a = In(i);
                let (lo, hi, target, parent) = (a.f(), a.f(), a.f(), a.f());
                (parent + mathf::clamp(mathf::delta_angle(parent, target), lo, hi)).out()
            }, Rows::Gun("clamp_yaw", 2))
        },
        // Entity reach: a BaseEntity subclass's static ctors under the routed icalls. The port
        // restates rsf-io gates.rs get_passthrough_amount's Kind::Or arm (it needs an Io graph).
        Case {
            assembly: "Assembly-CSharp",
            class: "ORSwitch",
            fields: &[("input1Amount", 1), ("input2Amount", 1)],
            input: |r| vec![inputs::int(r), inputs::int(r), inputs::int(r)],
            codes: "",
            ..sig("or_switch_passthrough", "", "", "GetPassthroughAmount(int)", "i>i", |i| {
                let mut a = In(i);
                a.i().max(a.i()).max(0).out()
            })
        },
    ]
}

pub fn all() -> Vec<Case> {
    let mut v = recorded();
    v.extend(crate::unity_cases::all());
    v
}

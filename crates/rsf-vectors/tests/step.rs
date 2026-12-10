//! `#[trace_locals]` (rsf-port) into `rsf_vectors::step`: names, lines and bytes; off when unarmed.

use rsf_vectors::step::{self, OurStep};

#[rsf_port::trace_locals]
fn speed(x: f32, z: f32) -> f32 {
    let sq = x * x + z * z;
    let (mut s, _unused) = (sq.sqrt(), "not a value");
    if s < 0.01 {
        s = 0.0;
    }
    s *= 1.0;
    if s > 100.0 {
        return 100.0;
    }
    s
}

fn traced(f: impl FnOnce()) -> Vec<OurStep> {
    step::arm();
    f();
    step::take()
}

#[test]
fn logs_lets_assignments_and_return() {
    let steps = traced(|| {
        speed(3.0, 4.0);
    });
    let names: Vec<_> = steps.iter().map(|s| s.name).collect();
    assert_eq!(names, ["sq", "s", "s", "return"]);
    assert_eq!(steps[0].bytes, 25f32.to_bits().to_le_bytes());
    assert_eq!(steps[3].bytes, 5f32.to_bits().to_le_bytes());
    assert!(steps.windows(2).all(|w| w[0].line <= w[1].line));
}

#[test]
fn early_return_and_branch() {
    let steps = traced(|| {
        speed(0.0, 0.001);
        speed(300.0, 0.0);
    });
    let names: Vec<_> = steps.iter().map(|s| s.name).collect();
    assert_eq!(names, ["sq", "s", "s", "s", "return", "sq", "s", "s", "return"]);
    assert_eq!(steps[8].bytes, 100f32.to_bits().to_le_bytes());
}

// the return's type only comes from the signature: ballista/ammo.rs's `return "Null player.".into()`
#[rsf_port::trace_locals]
fn message(ok: bool) -> String {
    if !ok {
        return "no".into();
    }
    let n = 2;
    n.to_string()
}

#[test]
fn uninferred_return_compiles() {
    let steps = traced(|| {
        assert_eq!(message(false), "no");
        assert_eq!(message(true), "2");
    });
    let names: Vec<_> = steps.iter().map(|s| s.name).collect();
    assert_eq!(names, ["n"], "a String isn't a StepVal: skipped");
}

#[rsf_port::trace_locals(ret = "estimatedSpeed2D")]
fn speed_2d(x: f32, z: f32) -> f32 {
    let f = |v: f32| -> f32 {
        return v * v;
    };
    (f(x) + f(z)).sqrt()
}

#[test]
fn ret_names_the_result_not_closure_returns() {
    let steps = traced(|| {
        speed_2d(3.0, 4.0);
    });
    let names: Vec<_> = steps.iter().map(|s| s.name).collect();
    assert_eq!(names, ["return", "return", "estimatedSpeed2D"]);
    assert_eq!(steps[2].bytes, 5f32.to_bits().to_le_bytes());
}

#[test]
fn unarmed_logs_nothing() {
    speed(1.0, 1.0);
    assert!(step::take().is_empty());
}

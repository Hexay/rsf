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
fn val_logs_what_vanilla_logs_and_skips_the_rest() {
    assert_eq!(step::val(&-2i32), Some((-2i32).to_le_bytes().to_vec()));
    assert_eq!(step::val(&1.5f64), Some(1.5f64.to_bits().to_le_bytes().to_vec()));
    assert_eq!(step::val(&[true, false]), Some([1i32.to_le_bytes(), 0i32.to_le_bytes()].concat()));
    assert_eq!(step::val(&[[1u8, 2], [3, 4]]), Some(vec![1, 2, 3, 4]));
    assert_eq!(step::val(&7usize), None, "C# has no usize: unlogged, as before");
    assert_eq!(step::val(&String::from("x")), None);
    assert_eq!(step::val(&(1f32, 2f32)), None);
    assert_eq!(step::val(&&3f32), None);
}

// shapes that broke an RSF_TRACE_LOCALS='*' build (2026-12-10): inference after the probe, `_ =`, a tuple
// assignment of fields, a variant in a let-else pattern, a cfg'd let, an attributed unit tail
#[derive(Default)]
struct Pair {
    a: Option<String>,
    b: Vec<u32>,
}

#[rsf_port::trace_locals]
fn shapes(p: &mut Pair, t: (Option<u8>, u32)) -> usize {
    let mut r = 0;
    let mut v = Vec::new();
    v.push(r);
    r += 1;
    _ = v.pop();
    (p.a, p.b) = (Some("x".into()), vec![1]);
    let (None, k) = t else { return r };
    #[cfg(any())]
    let gone = 1;
    r + k as usize + v.len()
}

#[rsf_port::trace_locals]
fn unit_tail(on: bool) {
    let x = 1f32;
    #[cfg(not(any()))]
    if on {
        let _ = x;
    }
}

#[test]
fn star_build_shapes_compile_and_log() {
    let steps = traced(|| {
        assert_eq!(shapes(&mut Pair::default(), (None, 4)), 5);
        unit_tail(true);
    });
    let names: Vec<_> = steps.iter().map(|s| s.name).collect();
    assert_eq!(names, ["k", "x"], "usize, Vec, Option and String locals are unlogged; u32 k and f32 x are");
}

#[test]
fn unarmed_logs_nothing() {
    speed(1.0, 1.0);
    assert!(step::take().is_empty());
}

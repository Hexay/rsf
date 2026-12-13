//! Replays tools/uioracle's `ease` vectors (the install's Facepunch.UnityEngine.dll called directly) and
//! requires every result to match bit for bit. Format: docs/client/UI-PORT.md § Vectors.
//! `RSF_UI_VECTORS=<file>` replays another file, `RSF_VECTORS=<src>` one scenario.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;

use rsf_leantween::ease::*;
use rsf_leantween::ease_bounce::*;
use serde_json::Value;

fn float(v: &Value) -> f32 {
    match v {
        Value::String(s) => f32::from_bits(u32::from_str_radix(&s[2..], 16).unwrap()),
        other => other.as_f64().unwrap() as f32,
    }
}

/// `EaseKind`: the overload with as many float parameters as `a`.
fn call(m: &str, a: &[f32]) -> f32 {
    let f3: fn(f32, f32, f32) -> f32 = match m {
        "closestRot" => return closest_rot(a[0], a[1]),
        "easeInOutQuadOpt2" => return ease_in_out_quad_opt2(a[0], a[1], a[2], a[3]),
        "easeInBack" => return ease_in_back(a[0], a[1], a[2], a[3]),
        "easeOutBack" => return ease_out_back(a[0], a[1], a[2], a[3]),
        "easeInOutBack" => return ease_in_out_back(a[0], a[1], a[2], a[3]),
        "easeInElastic" => return ease_in_elastic(a[0], a[1], a[2], a[3], a[4]),
        "easeOutElastic" => return ease_out_elastic(a[0], a[1], a[2], a[3], a[4]),
        "easeInOutElastic" => return ease_in_out_elastic(a[0], a[1], a[2], a[3], a[4]),
        "easeOutQuadOpt" => ease_out_quad_opt,
        "easeInQuadOpt" => ease_in_quad_opt,
        "easeInOutQuadOpt" => ease_in_out_quad_opt,
        "linear" => linear,
        "clerp" => clerp,
        "spring" => spring,
        "easeInQuad" => ease_in_quad,
        "easeOutQuad" => ease_out_quad,
        "easeInOutQuad" => ease_in_out_quad,
        "easeInCubic" => ease_in_cubic,
        "easeOutCubic" => ease_out_cubic,
        "easeInOutCubic" => ease_in_out_cubic,
        "easeInQuart" => ease_in_quart,
        "easeOutQuart" => ease_out_quart,
        "easeInOutQuart" => ease_in_out_quart,
        "easeInQuint" => ease_in_quint,
        "easeOutQuint" => ease_out_quint,
        "easeInOutQuint" => ease_in_out_quint,
        "easeInSine" => ease_in_sine,
        "easeOutSine" => ease_out_sine,
        "easeInOutSine" => ease_in_out_sine,
        "easeInExpo" => ease_in_expo,
        "easeOutExpo" => ease_out_expo,
        "easeInOutExpo" => ease_in_out_expo,
        "easeInCirc" => ease_in_circ,
        "easeOutCirc" => ease_out_circ,
        "easeInOutCirc" => ease_in_out_circ,
        "easeInBounce" => ease_in_bounce,
        "easeOutBounce" => ease_out_bounce,
        "easeInOutBounce" => ease_in_out_bounce,
        other => panic!("call {other}"),
    };
    f3(a[0], a[1], a[2])
}

#[test]
fn ease_vectors() {
    let file = std::env::var_os("RSF_UI_VECTORS")
        .map_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/vectors/ui/leantween/LeanTween.linear.jsonl"), PathBuf::from);
    let text = std::fs::read_to_string(&file).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
    let only = std::env::var("RSF_VECTORS").ok();
    let all: Vec<Value> = text.lines().filter(|l| !l.is_empty()).map(|l| serde_json::from_str(l).unwrap()).collect();
    assert!(!all.is_empty(), "no vector in {}", file.display());
    let (mut scenarios, mut records, mut fails) = (0, 0, Vec::new());
    for scenario in all.iter().filter(|s| only.as_deref().is_none_or(|o| o == s["src"].as_str().unwrap())) {
        scenarios += 1;
        let want = scenario["post"][0].as_array().unwrap();
        let calls = scenario["pre"]["calls"].as_array().unwrap();
        assert_eq!(want.len(), calls.len());
        for (n, (c, w)) in calls.iter().zip(want).enumerate() {
            records += 1;
            let a: Vec<f32> = c["a"].as_array().unwrap().iter().map(float).collect();
            let got = call(c["m"].as_str().unwrap(), &a);
            // `EaseKind.Hex`: every NaN is recorded as one.
            let bits = if got.is_nan() { 0x7fc0_0000 } else { got.to_bits() };
            if format!("{bits:08x}") != w.as_str().unwrap() {
                let vanilla = f32::from_bits(u32::from_str_radix(w.as_str().unwrap(), 16).unwrap());
                fails.push(format!("{}: call {n} {}{a:?}: vanilla {vanilla:?} ({}), ours {got:?} ({:08x})", scenario["src"].as_str().unwrap(), c["m"], w.as_str().unwrap(), got.to_bits()));
                break;
            }
        }
    }
    eprintln!("LeanTween ease vectors: {scenarios} scenarios, {records} records, {} differ", fails.len());
    for fail in fails.iter().take(12) {
        eprintln!("  {fail}");
    }
    assert!(fails.is_empty(), "{} of {scenarios} scenarios differ from the DLL", fails.len());
}

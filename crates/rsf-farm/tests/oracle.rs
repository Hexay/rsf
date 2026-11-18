//! Generic oracle rows (data/oracle, docs/truth/TRUTH-EXTRACTOR.md § Oracle) against this crate's ports.
#![allow(clippy::unwrap_used)]

use rsf_vectors::oracle::{Out, check, f32_of};
use serde_json::Value;

fn keys(v: &Value) -> Vec<[f32; 4]> {
    let k = |x: &Value, f: &str| f32_of(&x[f]);
    v.as_array().unwrap().iter().map(|x| [k(x, "time"), k(x, "value"), k(x, "inTangent"), k(x, "outTangent")]).collect()
}

#[test]
fn curve_climate() {
    check("curve-climate", |o, r| Some(vec![Out::F32(rsf_farm::curve::evaluate(&keys(o.state(r.t, "keys")), r.f32(0)))])).unwrap().assert();
}

#[test]
fn curve_random() {
    check("curve-random", |_, r| {
        let k = |i| [r.f32(i), r.f32(i + 1), r.f32(i + 2), r.f32(i + 3)];
        Some(vec![Out::F32(rsf_farm::curve::evaluate(&[k(0), k(4)], r.f32(8)))])
    })
    .unwrap()
    .assert();
}

#[test]
fn mathf_round_to_int() {
    check("mathf-round-to-int", |_, r| Some(vec![Out::I(rsf_farm::math::round_to_int(r.f32(0)).into())])).unwrap().assert();
}

#[test]
fn mathf_ceil_to_int() {
    check("mathf-ceil-to-int", |_, r| Some(vec![Out::I(rsf_farm::math::ceil_to_int(r.f32(0)).into())])).unwrap().assert();
}

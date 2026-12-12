//! rsf_ai::math's Facepunch `Vector3Ex` helpers against build 26139947's own outputs
//! (rsf-unity's `unity_math_cal.json`, MathOracle `normalize_xz` / `magnitude_xz` rows).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use rsf_ai::math::{magnitude_xz, normalize_xz_2d};

fn rows(op: &str) -> Vec<Vec<f32>> {
    let cal: serde_json::Value = serde_json::from_str(include_str!("../../../rsf-unity/src/unity_math_cal.json")).unwrap();
    cal["ops"][op]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r.as_array().unwrap().iter().map(|x| f32::from_bits(x.as_i64().unwrap() as i32 as u32)).collect())
        .collect()
}

fn check(op: &str, f: impl Fn([f32; 3]) -> Vec<f32>) {
    let rs = rows(op);
    assert!(rs.len() > 100, "{op}: {} rows", rs.len());
    let bad: Vec<String> = rs
        .iter()
        .filter_map(|r| {
            let got = f([r[0], r[1], r[2]]);
            let want = &r[3..3 + got.len()];
            (!got.iter().zip(want).all(|(a, b)| a.to_bits() == b.to_bits())).then(|| format!("{:?} got {got:?} want {want:?}", &r[..3]))
        })
        .collect();
    assert!(bad.is_empty(), "{op}: {} of {}: {:?}", bad.len(), rs.len(), &bad[..bad.len().min(4)]);
}

#[test]
fn normalize_xz_matches_vanilla() {
    check("normalize_xz", |v| normalize_xz_2d(v).to_vec());
}

#[test]
fn magnitude_xz_matches_vanilla() {
    check("magnitude_xz", |v| vec![magnitude_xz(v)]);
}

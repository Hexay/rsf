//! agent/rotation.rs's native stand-ins against build 26139947's own outputs (rsf-unity's
//! `unity_math_cal.json`, MathOracle): `look_rotation` rows with up = Y, and `transform` rows'
//! `root.rotation = q` read back (a Transform rotation write). The pre-rsf-unity copies failed
//! 30/305 and 26/250 of these.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use rsf_ai::agent::rotation::{look_rotation_native, store_rotation};

fn rows(op: &str) -> Vec<Vec<f32>> {
    let cal: serde_json::Value = serde_json::from_str(include_str!("../../../rsf-unity/src/unity_math_cal.json")).unwrap();
    cal["ops"][op]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r.as_array().unwrap().iter().map(|x| f32::from_bits(x.as_i64().unwrap() as i32 as u32)).collect())
        .collect()
}

fn mismatches(rows: &[Vec<f32>], f: impl Fn(&[f32]) -> [f32; 4], out: usize) -> Vec<String> {
    rows.iter()
        .filter_map(|r| {
            let got = f(r);
            let want = &r[out..out + 4];
            (!got.iter().zip(want).all(|(a, b)| a.to_bits() == b.to_bits())).then(|| format!("{:?} got {got:?} want {want:?}", &r[..out]))
        })
        .collect()
}

#[test]
fn look_rotation_native_matches_vanilla() {
    let up_y: Vec<Vec<f32>> = rows("look_rotation").into_iter().filter(|r| r[3..6].iter().map(|x| x.to_bits()).eq([0.0f32, 1.0, 0.0].map(f32::to_bits))).collect();
    assert!(up_y.len() > 100);
    let bad = mismatches(&up_y, |r| look_rotation_native([r[0], r[1], r[2]]), 6);
    assert!(bad.is_empty(), "{} of {}: {:?}", bad.len(), up_y.len(), &bad[..bad.len().min(4)]);
}

#[test]
fn store_rotation_matches_transform_write() {
    let rs = rows("transform");
    let bad = mismatches(&rs, |r| store_rotation([r[0], r[1], r[2], r[3]]), 21);
    assert!(bad.is_empty(), "{} of {}: {:?}", bad.len(), rs.len(), &bad[..bad.len().min(4)]);
}

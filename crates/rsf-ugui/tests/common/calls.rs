//! uioracle's `call` scenarios (CallGen / CallKind): static methods, one record per call.

use rsf_ugui::scroll_math::*;
use serde_json::Value;

use super::{float, int};

fn hex(values: &[f32]) -> String {
    values.iter().map(|v| format!("{:08x}", v.to_bits())).collect()
}

/// `CallKind.Call`
fn call(m: &str, a: &[f32], i: &[i32]) -> String {
    let v = |at: usize| [a[at], a[at + 1], a[at + 2]];
    match m {
        "offset" => {
            let movement = [MovementType::Unrestricted, MovementType::Elastic, MovementType::Clamped][i[2] as usize];
            hex(&internal_calculate_offset(&Bounds::new(v(0), v(3)), &Bounds::new(v(6), v(9)), i[0] != 0, i[1] != 0, movement, [a[12], a[13]]))
        }
        "adjust" => {
            let (mut size, mut pos) = (v(8), v(11));
            adjust_bounds(&Bounds::new(v(0), v(3)), [a[6], a[7]], &mut size, &mut pos);
            hex(&size) + &hex(&pos)
        }
        "bounds" => {
            let b = internal_get_bounds(&[v(0), v(3), v(6), v(9)], a[12..28].try_into().unwrap());
            hex(&b.center) + &hex(&b.extents)
        }
        "rubber" => hex(&[rubber_delta(a[0], a[1])]),
        "damp" => {
            let mut velocity = a[2];
            let o = smooth_damp(a[0], a[1], &mut velocity, a[3], a[4], a[5]);
            hex(&[o, velocity])
        }
        other => panic!("call {other}"),
    }
}

pub fn replay(scenario: &Value) -> Vec<String> {
    let calls = scenario["pre"]["calls"].as_array().unwrap();
    calls
        .iter()
        .map(|c| {
            let a: Vec<f32> = c["a"].as_array().unwrap().iter().map(float).collect();
            let i: Vec<i32> = c.get("i").and_then(Value::as_array).into_iter().flatten().map(int).collect();
            call(c["m"].as_str().unwrap(), &a, &i)
        })
        .collect()
}

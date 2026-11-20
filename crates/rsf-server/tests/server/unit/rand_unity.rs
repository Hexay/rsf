//! Against vanilla's own `UnityEngine.Random` outputs: tools/tap's calibration block from build
//! 26139947 (`unity_cal.json`: each op's outputs as f32 bits and the state after it).

use rsf_server::rand::unity::UnityRandom;

#[derive(serde::Deserialize)]
struct Cal {
    cal: Vec<Entry>,
}

#[derive(serde::Deserialize)]
struct Entry {
    op: String,
    v: Vec<i32>,
    s: [u32; 4],
}

/// Vanilla's transcendentals are its platform's libm (see `unity::sin`): the Linux server's block
/// differs from the Windows one at #39.
fn entries() -> Vec<Entry> {
    #[cfg(target_os = "linux")]
    let text = include_str!("../../../src/rand/unity_cal_linux.json");
    #[cfg(not(target_os = "linux"))]
    let text = include_str!("../../../src/rand/unity_cal.json");
    serde_json::from_str::<Cal>(text).unwrap().cal
}

fn bits(v: &[f32]) -> Vec<i32> {
    v.iter().map(|f| f.to_bits() as i32).collect()
}

#[test]
fn every_op_matches_vanilla_bit_for_bit() {
    let mut g = UnityRandom::from_state([0; 4]);
    for (i, e) in entries().into_iter().enumerate() {
        let got: Vec<f32> = match e.op.as_str() {
            op if op.starts_with("init ") => {
                g = UnityRandom::init_state(op[5..].parse().unwrap());
                vec![]
            }
            "value" => vec![g.value()],
            "range -1 1" => vec![g.range(-1.0, 1.0)],
            "range 2.5 3" => vec![g.range(2.5, 3.0)],
            "range_int 0 10" => vec![g.range_int(0, 10) as f32],
            "range_int 1 100000" => vec![g.range_int(1, 100_000) as f32],
            "range_int 5 -5" => vec![g.range_int(5, -5) as f32],
            "inside_unit_circle" => {
                let (x, y) = g.inside_unit_circle();
                vec![x, y]
            }
            "inside_unit_sphere" => g.inside_unit_sphere().to_vec(),
            "on_unit_sphere" => g.on_unit_sphere().to_vec(),
            "rotation" => g.rotation().to_vec(),
            op => panic!("unknown op {op}"),
        };
        let want: Vec<f32> = e.v.iter().map(|&b| f32::from_bits(b as u32)).collect();
        assert_eq!(bits(&got), e.v, "#{i} {}: got {got:?}, vanilla {want:?}", e.op);
        assert_eq!(g.s, e.s, "#{i} {}: state", e.op);
    }
}

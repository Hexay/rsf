use bevy_ecs::prelude::*;
use rsf_server::metabolism::weather::*;

/// WaterCatcher.CollectWater's recorded Climate callees (io-kinetic, weather.fog 0.4 /
/// weather.rain 0.6, temperate ground).
#[test]
fn collect_water_callees() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/vectors/io-kinetic/WaterCatcher.CollectWater.jsonl");
    let text = std::fs::read_to_string(path).unwrap();
    let mut world = World::new();
    let var = |n: &str, v: &str| format!(r#"{{"fullName":"{n}","current":"{v}","type":"Single","flags":[],"variable":true}}"#);
    let json = format!("[{},{}]", var("weather.fog", "0.4"), var("weather.rain", "0.6"));
    world.insert_resource(crate::conn::convars::ConsoleVars::from_json(&json).unwrap());
    let mut n = 0;
    for line in text.lines() {
        for (f, pos, ret) in callees(&serde_json::from_str(line).unwrap()) {
            let at = rsf_physics::v3(pos[0], pos[1], pos[2]);
            let got = match f.as_str() {
                "Climate.GetFog" => fog(&world, at),
                "Climate.GetRain" => rain(&world, at),
                "Climate.GetSnow" => snow(&world, at),
                _ => continue,
            };
            assert_eq!(got.to_bits(), ret, "{f} at {pos:?}");
            n += 1;
        }
    }
    assert!(n >= 6, "{n} climate callees");
}

fn bits(v: &serde_json::Value) -> u32 {
    u32::from_str_radix(v.as_str().unwrap().trim_start_matches("0x"), 16).unwrap()
}

fn callees(v: &serde_json::Value) -> Vec<(String, [f32; 3], u32)> {
    let mut out = Vec::new();
    let mut stack = vec![v];
    while let Some(v) = stack.pop() {
        match v {
            serde_json::Value::Object(m) => {
                if let (Some(f), Some(p), Some(r)) = (m.get("fn").and_then(|f| f.as_str()), m.get("args").and_then(|a| a.get("position")), m.get("ret"))
                    && f.starts_with("Climate.")
                {
                    let p: Vec<f32> = p.as_array().unwrap().iter().map(|x| f32::from_bits(bits(x))).collect();
                    out.push((f.to_string(), [p[0], p[1], p[2]], bits(r)));
                }
                stack.extend(m.values());
            }
            serde_json::Value::Array(a) => stack.extend(a),
            _ => {}
        }
    }
    out
}

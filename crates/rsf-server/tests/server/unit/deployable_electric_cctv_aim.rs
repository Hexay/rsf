use rsf_physics::{Vec3, v3};
use rsf_server::deployable::electric::cctv_aim::*;
use rsf_server::math::unity::transform::Local;

fn bits(v: &serde_json::Value) -> f32 {
    f32::from_bits(u32::from_str_radix(v.as_str().unwrap().trim_start_matches("0x"), 16).unwrap())
}

fn vec(v: &serde_json::Value) -> Vec<f32> {
    v.as_array().unwrap().iter().map(bits).collect()
}

/// Vanilla's SetLookingAtPoint vectors (data/scenarios/cctv.txt): yaw position and aim, bit for bit.
#[test]
fn set_looking_at_point_vectors() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/vectors/CCTV_RC.SetLookingAtPoint.jsonl");
    let mut n = 0;
    for line in std::fs::read_to_string(path).unwrap().lines() {
        let rec: serde_json::Value = serde_json::from_str(line).unwrap();
        let pre = &rec["pre"]["nodes"][0]["v"];
        let post = &rec["post"]["nodes"][0]["v"];
        let (p, r) = (vec(&pre["transform.position"]), vec(&pre["transform.rotation"]));
        let root = [Local { position: v3(p[0], p[1], p[2]), rotation: rsf_physics::quat(r[0], r[1], r[2], r[3]), scale: Vec3::ONE }];
        let (pc, yc) = (vec(&pre["pitchClamp"]), vec(&pre["yawClamp"]));
        let rig = Rig { ptz: pre["hasPTZ"].as_bool().unwrap(), pitch_clamp: [pc[0], pc[1]], yaw_clamp: [yc[0], yc[1]] };
        let yp = vec(&pre["yaw.position"]);
        let got = yaw_position(&root, rig.ptz);
        assert_eq!([got.x, got.y, got.z].map(f32::to_bits), [yp[0], yp[1], yp[2]].map(f32::to_bits), "yaw.position {line}");
        let pt = vec(&rec["args"]["point"]);
        let (pitch, yaw) = looking_at(&root, rig, v3(pt[0], pt[1], pt[2]));
        let want = |k: &str| post.get(k).or(pre.get(k)).map(bits).unwrap();
        assert_eq!((pitch.to_bits(), yaw.to_bits()), (want("pitchAmount").to_bits(), want("yawAmount").to_bits()), "aim {line}");
        n += 1;
    }
    assert_eq!(n, 4);
}

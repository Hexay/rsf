use rsf_server::metabolism::sun::*;
use serde_json::Value;

fn oracle() -> Option<Value> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../out/truth/26139947/tod.json");
    let Ok(text) = std::fs::read_to_string(&path) else {
        eprintln!("skip: no {}", path.display());
        return None;
    };
    serde_json::from_str(&text).ok()
}

fn ulps(a: f32, b: f32) -> u32 {
    (a.to_bits() as i64 - b.to_bits() as i64).unsigned_abs() as u32
}

/// 572 of the 576 zenith/azimuth samples are exact; the rest within 11 ulps (see the module doc).
#[test]
fn celestials_match_vanilla() {
    let Some(v) = oracle() else { return };
    let Some(sky) = Sky::from_json(&v) else { panic!("tod.json: no world/dome") };
    let (mut inexact, mut worst_ulps, mut worst_pos, mut night_wrong) = (0, 0, 0f32, 0);
    for r in v["samples"].as_array().into_iter().flatten() {
        let date: Vec<i32> = r["date"].as_str().unwrap_or_default().split('-').filter_map(|p| p.parse().ok()).collect();
        let (Some(hour), &[y, m, d]) = (hex(&r["hour"]), &date[..]) else { panic!("bad sample {r}") };
        let s = celestials(&sky, (y, m, d), hour);
        let want = |k: &str| hex(&r[k]).unwrap_or(f32::NAN);
        for (got, k) in [(s.zenith, "zenith"), (s.azimuth, "azimuth")] {
            let u = ulps(got, want(k));
            inexact += usize::from(u != 0);
            worst_ulps = worst_ulps.max(u);
        }
        night_wrong += usize::from(s.is_night() != (r["isNight"].as_bool() == Some(true)));
        let Some(p) = hex3(&r["sun"]) else { panic!("bad sun {r}") };
        worst_pos = worst_pos.max((s.world_position(&sky) - p).length());
    }
    assert!(inexact <= 4 && worst_ulps <= 16, "{inexact} inexact, worst {worst_ulps} ulps");
    assert_eq!(night_wrong, 0);
    assert!(worst_pos < 0.01, "sun position off by {worst_pos}");
}

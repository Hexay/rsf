use rsf_server::truth::horse::*;

#[test]
fn breed_scales_start_health() {
    let j = serde_json::json!({"startHealth": 400.0, "breeds": [{"maxHealth": 1.0}, {"maxHealth": 1.1}, null]});
    let b = HorseBreeds::from_json(&j);
    assert_eq!(b.max_health(0), Some(400.0));
    assert_eq!(b.max_health(1), Some(400.0 * 1.1f32));
    assert_eq!((b.max_health(2), b.max_health(3), b.max_health(-1)), (None, None, None));
}

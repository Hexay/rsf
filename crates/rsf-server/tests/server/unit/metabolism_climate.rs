use rsf_server::metabolism::climate::*;
use crate::math::curve::evaluate_loop;

#[test]
fn curves_by_biome_index() {
    let json = r#"{"Temperate": {"temperature": [[0.0, 8.0, 0.0, 0.0], [14.0, 22.0, 0.0, 0.0]]},
                   "Arctic": {"temperature": [[0.0, -35.0, 0.0, 0.0]]}}"#;
    let c = Climate::from_json(json).unwrap();
    assert_eq!(index(2), 1, "Temperate");
    assert_eq!(index(8), 3, "Arctic");
    assert_eq!(evaluate_loop(&c.curves[index(2)], 14.0), 8.0, "the last key wraps to the first");
    // Not exactly 15: the native cache rounds 1/dx before squaring it.
    assert!((evaluate_loop(&c.curves[index(2)], 7.0) - 15.0).abs() < 1e-5, "flat tangents: the midpoint");
    assert_eq!(evaluate_loop(&c.curves[index(8)], 12.0), -35.0);
    assert!(c.curves[index(1)].is_empty(), "absent biome");
}

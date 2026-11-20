use rsf_physics::terrain::deep_sea;

use rsf_server::deep_sea_terrain::*;

#[test]
fn blit_centres_the_source_on_the_entity() {
    let b = Baked { world_size: 512.0, dimension: 64, info: (0.0, 1.0), heights: vec![0; 64 * 64] };
    let mut hits = Vec::new();
    blit(&b, 1025, -5900.0, 0.0, 0.0, |si, di| hits.push((si, di)));
    assert!(hits.len() > 64 * 64 && hits.iter().all(|&(s, d)| s < 64 * 64 && d < 1025 * 1025));
    assert_eq!(hits.iter().find(|h| h.1 == 512 * 1025 + 512).map(|h| h.0), Some(32 * 64 + 32));
    assert_eq!(deep_sea::floor_layer(2)[0], deep_sea::float2short(0.45));
}

use super::*;

fn slope(res: usize) -> Heightfield {
    // Rises 100 shorts per vertex in x.
    let raw: Vec<i16> = (0..res * res).map(|i| ((i % res) * 100) as i16).collect();
    Heightfield::new(res, 100.0, v3(-50.0, -500.0, -50.0), &raw)
}

fn flat() -> Heightfield {
    Heightfield::new(17, 100.0, v3(-50.0, -500.0, -50.0), &[0; 17 * 17])
}

fn height_at(hf: &Heightfield, x: f32) -> f32 {
    let cell = 100.0 / (hf.res - 1) as f32;
    let per_vertex = 100.0 * SHORT_2_FLOAT * SIZE_Y;
    -500.0 + (x + 50.0) / cell * per_vertex
}

const DOWN: Vec3 = v3(0.0, -1.0, 0.0);

#[test]
fn a_down_ray_lands_on_the_plane() {
    let hf = slope(33);
    let hit = hf
        .cast(0.0, v3(3.3, 100.0, 7.1), DOWN, 10_000.0)
        .unwrap_or_else(|| panic!("no hit"));
    assert!((hit.point.y - height_at(&hf, 3.3)).abs() < 1e-3, "{hit:?}");
    assert!(hit.normal.y > 0.0 && hit.normal.x < 0.0);
}

#[test]
fn from_below_and_off_the_edge_miss() {
    let hf = slope(33);
    assert!(
        hf.cast(0.0, v3(3.3, -900.0, 7.1), v3(0.0, 1.0, 0.0), 10_000.0)
            .is_none()
    );
    assert!(hf.cast(0.0, v3(80.0, 100.0, 0.0), DOWN, 10_000.0).is_none());
}

#[test]
fn a_sphere_sweep_stops_radius_above_the_ground() {
    let hit = flat()
        .cast(0.5, v3(1.0, -490.0, 1.0), DOWN, 100.0)
        .unwrap_or_else(|| panic!("no hit"));
    assert!(
        (hit.t - 9.5).abs() < 1e-3 && (hit.point.y + 500.0).abs() < 1e-3,
        "{hit:?}"
    );
}

#[test]
fn overlap_touches_the_surface_but_not_below_it() {
    let hf = flat();
    let sphere = |y: f32| Volume::Sphere {
        center: v3(0.0, y, 0.0),
        radius: 0.5,
    };
    assert!(hf.overlaps(&sphere(-499.8)));
    assert!(!hf.overlaps(&sphere(-499.0)));
    assert!(!hf.overlaps(&sphere(-510.0)));
}

use super::*;

/// A smooth, aperiodic test pattern; `zoom` scales it about the centre, `off` shifts it.
fn pattern(w: usize, h: usize, zoom: f64, off: [f64; 2]) -> Plane {
    let mut p = Plane::new(w, h);
    let (cx, cy) = (w as f64 / 2.0, h as f64 / 2.0);
    for y in 0..h {
        for x in 0..w {
            let u = (x as f64 - cx - off[0]) / zoom;
            let v = (y as f64 - cy - off[1]) / zoom;
            let f = (u * 0.21).sin() * (v * 0.13).cos()
                + (u * 0.05 + v * 0.07).sin()
                + ((u * u + v * v).sqrt() * 0.11).sin();
            p.v[y * w + x] = f as f32;
        }
    }
    p
}

fn scene(w: usize, h: usize, zoom: f64, off: [f64; 2]) -> Plane {
    crate::edges::sobel(&pattern(w, h, zoom, off))
}

#[test]
fn recovers_shift_and_scale() {
    let (w, h) = (192, 128);
    let mask = vec![true; w * h];
    let a = scene(w, h, 1.0, [0.0, 0.0]);
    let same = align(&a, &a, &mask);
    assert!(
        same.shift[0].abs() < 0.2 && same.shift[1].abs() < 0.2,
        "{same:?}"
    );
    assert!(
        (same.scale - 1.0).abs() < 0.002 && same.parallax_px < 1.0,
        "{same:?}"
    );
    let moved = align(&a, &scene(w, h, 1.0, [6.0, -3.0]), &mask);
    assert!(
        (moved.shift[0] - 6.0).abs() < 0.6 && (moved.shift[1] + 3.0).abs() < 0.6,
        "{moved:?}"
    );
    let zoomed = align(&a, &scene(w, h, 1.04, [0.0, 0.0]), &mask);
    assert!((zoomed.scale - 1.04).abs() < 0.006, "{zoomed:?}");
}

/// The camera-shift case: far content (top two rows) barely moves, near content (bottom row,
/// strong gradients) moves a lot. Scale must stay 1 and the near row must read as parallax.
#[test]
fn parallax_does_not_bend_scale() {
    let (w, h) = (640, 360);
    let mask = vec![true; w * h];
    let split = h * 2 / 3;
    let compose = |near_off: f64| {
        let far = pattern(w, h, 1.0, [0.0, 0.0]);
        let near = pattern(w, h, 0.7, [near_off, 0.0]);
        let mut p = far.clone();
        for y in split..h {
            for x in 0..w {
                p.v[y * w + x] = 3.0 * near.v[y * w + x];
            }
        }
        crate::edges::sobel(&p)
    };
    let al = align(&compose(0.0), &compose(-60.0), &mask);
    assert!((al.scale - 1.0).abs() < 0.003, "{al:?}");
    assert!(
        al.shift[0].abs() < 1.0,
        "far content sets the shift: {al:?}"
    );
    assert!(al.parallax_px > 40.0, "{al:?}");
}

#[test]
fn angle_conversions() {
    let (yaw, pitch) = view_error_deg([0.0, 0.0], 720, 75.0);
    assert_eq!((yaw, pitch), (0.0, 0.0));
    let f = 360.0 / (37.5f64).to_radians().tan();
    let (yaw, _) = view_error_deg([f * 1f64.to_radians().tan(), 0.0], 720, 75.0);
    assert!((yaw + 1.0).abs() < 1e-9, "content right = ours turned left");
    let tan_ratio = (38.5f64.to_radians().tan()) / (37.5f64.to_radians().tan());
    assert!((implied_fov_deg(1.0 / tan_ratio, 75.0) - 77.0).abs() < 1e-9);
}

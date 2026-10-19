use super::*;

fn frame(w: usize, h: usize, f: impl Fn(usize, usize) -> [f32; 3]) -> Frame {
    Frame {
        w,
        h,
        px: (0..w * h).map(|i| f(i % w, i / w)).collect(),
    }
}

/// Aperiodic, so alignment has one clear peak.
fn pattern(x: usize, y: usize) -> [f32; 3] {
    let (u, v) = (x as f32 - 48.0, y as f32 - 32.0);
    let f = (u * 0.21).sin() * (v * 0.13).cos()
        + (u * 0.05 + v * 0.07).sin()
        + ((u * u + v * v).sqrt() * 0.11).sin();
    let v = (f * 0.15 + 0.5).clamp(0.0, 1.0);
    [v, v * 0.8, v * 0.6]
}

#[test]
fn identical_frames_pass_and_a_grey_patch_is_colour() {
    let a = frame(96, 64, pattern);
    let (m, _) = measure(&a, &a, &[], None, 75.0, 1.0);
    assert!(
        m.views_match && m.de_mean < 1e-6 && (m.ssim - 1.0).abs() < 1e-6 && m.edge_f1 > 0.999,
        "{m:?}"
    );
    assert!(judge(&m, &Thresholds::default()).is_empty());
    let grey = frame(96, 64, |x, y| {
        if x > 48 && y > 32 {
            [0.5; 3]
        } else {
            pattern(x, y)
        }
    });
    let (m, _) = measure(&a, &grey, &[], None, 75.0, 1.0);
    let f = judge(&m, &Thresholds::default());
    assert!(f.iter().any(|f| f.metric == "de_p95"), "{f:?} {m:?}");
    let (masked, _) = measure(&a, &grey, &[[0.5, 0.5, 0.5, 0.5]], None, 75.0, 1.0);
    assert!(masked.de_mean < 1e-6, "mask hides the patch");
}

#[test]
fn unrelated_views_fail_view_match_only() {
    let a = frame(96, 64, pattern);
    let b = frame(96, 64, |x, y| {
        let v = ((x as f32 * 0.07 + y as f32 * 0.41).sin() * 0.4 + 0.5).clamp(0.0, 1.0);
        [v * 0.6, v, v * 0.9]
    });
    let (m, _) = measure(&a, &b, &[], None, 75.0, 1.0);
    let f = judge(&m, &Thresholds::default());
    assert!(!m.views_match, "{m:?}");
    assert_eq!(f.len(), 1);
    assert_eq!(f[0].metric, "view_match");
    assert!(diagnose(&m, &f, 75.0)[0].starts_with("views don't match"));
}

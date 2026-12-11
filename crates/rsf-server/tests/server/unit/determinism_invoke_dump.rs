use rsf_server::determinism::invoke_dump::cs_r;

#[test]
fn formats_as_mono_r() {
    for (v, s) in [(0.1f32, "0.1"), (-1.0, "-1"), (0.0, "0"), (30.0, "30"), (1e-5, "1E-05"), (1e-4, "0.0001"), (12_345_678.0, "12345678"), (0.03125, "0.03125"), (f32::NAN, "NaN")] {
        assert_eq!(cs_r(v), s, "{v}");
    }
}

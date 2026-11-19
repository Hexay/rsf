#[test]
fn override_reads_the_curve_at_zero() {
    let v = serde_json::json!({ "recoil": { "overrideAimconeWithCurve": true, "aimconeCurveScale": 1.25,
        "aimconeCurve": [[0.0, -0.0005493164, 6.56, 6.56], [0.5, 1.0, 0.03, 0.03]], "newRecoilOverride": null } });
    assert_eq!(rsf_server::truth::recoil::aimcone_curve(&v), -0.0005493164f32 * 1.25);
    assert_eq!(rsf_server::truth::recoil::aimcone_curve(&serde_json::json!({ "recoil": "RecoilProperties:AR.Recoil" })), 0.0);
}

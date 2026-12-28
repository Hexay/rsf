/// The parachute's flight fields as entities.json has them.
pub fn tuning() -> Tuning {
    let v = serde_json::json!({"DamageTester": 1.0, "ConstantForwardForce": 35.0, "ForwardForceMode": "VelocityChange", "TurnForceMode": "Acceleration",
        "BackInputForceMultiplier": 0.6, "ForwardTiltAcceleration": 50.0, "TurnForce": 5.0, "UprightLerpForce": 25.0,
        "TargetDrag": 5.0, "TargetAngularDrag": 1.5,
        "DragCurve": [[0.0, 0.0, 0.0, 0.0], [1.0, 1.0, 0.0, 0.0]], "DragDamageCurve": [[0.0, 0.2, 0.0, 0.0], [1.0, 1.0, 0.0, 0.0]],
        "MassDamageCurve": [[0.0, 100.0, 0.0, 0.0], [1.0, 1.0, -29.0, -29.0]],
        "DamageHorizontalVelocityCurve": [[0.0, 5.0, 0.0, 15.0], [1.0, 20.0, 15.0, 0.0]]});
    Tuning::of(v.as_object().unwrap()).unwrap()
}

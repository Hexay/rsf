#[test]
fn a_cannonball_spawn_checks_and_a_mortar_shell_curves() {
    let json = r#"{"prefabs": [
        {"prefabID": 1199568476, "serverProjectileType": "ServerProjectile", "colliders": [],
         "serverProjectile": {"speed": 55.0, "gravityModifier": 2.0, "runSpawnHitChecks": 1,
                              "initialVelocity": {"x": 0.0, "y": 1.5, "z": 0.0}}},
        {"prefabID": 3093831259, "serverProjectileType": "MortarServerProjectile", "colliders": [],
         "serverProjectile": {"speed": 15.0, "gravityModifier": 0.5, "runSpawnHitChecks": 0}}]}"#;
    let m = rsf_server::weapons::data::parse(json).unwrap();
    let ball = m[&1_199_568_476].server_projectile.unwrap();
    assert!(ball.run_spawn_hit_checks && !ball.mortar);
    assert_eq!(ball.initial_velocity, rsf_physics::v3(0.0, 1.5, 0.0));
    let shell = m[&3_093_831_259].server_projectile.unwrap();
    assert!(shell.mortar && !shell.run_spawn_hit_checks);
    assert_eq!(shell.initial_velocity, rsf_physics::Vec3::ZERO);
}

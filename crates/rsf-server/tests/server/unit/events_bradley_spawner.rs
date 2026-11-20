#[test]
fn launch_site_parses_links_and_speed_zones() {
    let h = |v: f32| format!("\"{:08x}\"", v.to_bits());
    let v3 = |x: f32, y: f32, z: f32| format!("[{},{},{}]", h(x), h(y), h(z));
    let text = format!(
        r#"{{"prefab":"p","initialSpawn":true,"interest":[{a}],"nodes":[{{"position":{a},"linked":[1]}},{{"position":{b},"linked":[0],"straightaway":true}}],
        "speedZones":[{{"position":{a},"lossyScale":{one},"rotation":[{z},{z},{z},{w}],"boundsCenter":{zero},"boundsExtents":{ext},"maxVelocityPerSec":{max}}}]}}"#,
        a = v3(10.0, 0.0, 0.0),
        b = v3(20.0, 0.0, 0.0),
        one = v3(1.0, 1.0, 1.0),
        zero = v3(0.0, 0.0, 0.0),
        ext = v3(5.0, 5.0, 5.0),
        z = h(0.0),
        w = h(1.0),
        max = h(3.0),
    );
    let s = rsf_server::events::bradley::spawner::parse(&serde_json::from_str(&text).unwrap()).unwrap();
    assert!(s.initial_spawn && s.path.base);
    assert_eq!(s.path.nodes[0].linked, vec![1]);
    assert!(s.path.nodes[1].straightaway);
    let z = &s.path.speed_zones[0];
    assert_eq!(z.max, 3.0);
    assert!(z.bounds.contains(rsf_physics::v3(12.0, 1.0, 0.0)));
    assert!(!z.bounds.contains(rsf_physics::v3(16.0, 0.0, 0.0)));
}

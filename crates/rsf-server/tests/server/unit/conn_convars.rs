use rsf_server::conn::convars::*;

#[test]
fn values_print_as_their_type() {
    assert_eq!(parse(Kind::Int, "3.9"), "3");
    assert_eq!(parse(Kind::Int, "x"), "0");
    assert_eq!(parse(Kind::Float, "0.50"), "0.5");
    assert_eq!(parse(Kind::Bool, "true"), "True");
    assert_eq!(parse(Kind::Bool, "0"), "False");
    assert_eq!(quote_safe(r#"a"b"#), r#""a\"b""#);
}

/// Vanilla's replies (data/scenarios/cs-format.txt, rows f10–f15): a float prints as Mono G7,
/// while the field keeps full precision.
#[test]
fn float_replies_are_mono_g7() {
    let mut world = bevy_ecs::world::World::new();
    let json = r#"[{"fullName":"ai.debugmovespacing","current":"2","type":"Single","flags":["ServerAdmin"],"variable":true}]"#;
    world.insert_resource(ConsoleVars::from_json(json).unwrap());
    for (set, want) in [("1019.52783", "1019.528"), ("0.00001", "1E-05"), ("12345678", "1.234568E+07"), ("1.005", "1.005"), ("0.1", "0.1"), ("2", "2")] {
        let got = run(&mut world, "ai.debugmovespacing", set, true);
        assert_eq!(got.as_deref(), Some(format!("ai.debugmovespacing: \"{want}\"").as_str()), "set {set}");
    }
    run(&mut world, "ai.debugmovespacing", "1019.52783", true);
    assert_eq!(world.resource::<ConsoleVars>().get("ai.debugmovespacing"), Some("1019.52783"), "stored exact");
}

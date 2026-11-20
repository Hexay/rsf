#[test]
fn parses_typed_lines_with_spawn_frames() {
    let log = "[rsf-tap] typed 5136 1429756914 0x43e3cb93 0xc247f6a0 0xc39d7f86 0x00000000 0x3f797901 0x00000000 0xbe65c2db 0x3f800000 0x3f800000 0x3f800000\n\
               [rsf-tap] typed 5136 1429756914 0x43e3cb93 0xc247f6a0 0xc39d7f86 0x00000000 0x3f797901 0x00000000 0xbe65c2db 0x3f800000 0x3f800000 0x3f800000\n";
    let spawns = r#"{"ev":"spawn","f":1932,"id":5136,"prefab":1429756914}"#;
    let pins = rsf_server::populate::collider_pins::parse(log, spawns);
    assert_eq!(pins.len(), 1);
    assert_eq!((pins[0].frame, pins[0].prefab, pins[0].pos.x.to_bits(), pins[0].rot.w.to_bits()), (1932, 1429756914, 0x43e3cb93, 0xbe65c2db));
}

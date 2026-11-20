use rsf_server::watch::spec::Spec;

#[test]
fn parses_every_key() {
    let s = Spec::parse("ids=12668,3606; prefab=Rabbit; players; frames=10-; time=-20.5; every=2; statics=A.B.C; fields=x.y,z").unwrap();
    assert_eq!(s.ids, vec![12668, 3606]);
    assert!(s.players && s.prefab("assets/rust.ai/agents/rabbit/rabbit.prefab"));
    assert_eq!((s.frames, s.time, s.every), ((Some(10), None), (None, Some(20.5)), 2));
    assert_eq!((s.statics.len(), s.fields.len()), (1, 2));
    assert!(s.due(12, 1.0) && !s.due(11, 1.0) && !s.due(12, 21.0) && !s.due(8, 1.0));
    assert!(Spec::parse("bogus=1").is_err());
}

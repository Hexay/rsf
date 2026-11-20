use rsf_server::console::*;

#[test]
fn names_get_global_and_lose_case() {
    let a = Arg::parse(Source::Server, "  BanID 7656 \"a b\" r ").unwrap();
    assert_eq!((a.name.as_str(), a.full.as_str()), ("global.banid", "7656 \"a b\" r"));
    assert_eq!(a.args.0, ["7656", "a b", "r"]);
    assert_eq!(Arg::parse(Source::Server, "server.writecfg").unwrap().parts(), ("server", "writecfg"));
    assert_eq!(Arg::parse(Source::Server, "say a.b").unwrap().name, "global.say");
    assert!(Arg::parse(Source::Server, "   ").is_none());
    assert!(Arg::parse(Source::Server, "x.").is_none());
}

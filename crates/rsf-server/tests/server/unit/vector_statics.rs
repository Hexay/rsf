use rsf_server::vector::statics::*;

#[test]
fn statics_match_type_globs() {
    let ex = Excludes(vec!["Facepunch.Rust.Profiling.EntityProfiler::*".into(), "ConVar.Server::netcachesize".into()]);
    assert!(ex.static_excluded("Facepunch.Rust.Profiling.EntityProfiler.killed"));
    assert!(ex.static_excluded("ConVar.Server.netcachesize"));
    assert!(!ex.static_excluded("ConVar.Server.savecachesize"));
    let ex = Excludes(vec!["EntityRef*::*".into(), "A.Profiler::*".into(), "BaseCombatEntity::startHealth".into()]);
    assert!(ex.field_excluded("startHealth") && !ex.field_excluded("pendingWork"));
    assert!(glob("a*c*", "abcd") && !glob("a*c", "abcd"));
}

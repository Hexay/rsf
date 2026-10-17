//! Runs the `mods/hello` component through the host runtime. Needs `task mods` first; a missing
//! artifact fails loudly rather than skipping.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use rsf_host::commands::{KIND_CHAT_TO, KIND_LOG, KIND_SPAWN_ENTITY};
use rsf_host::mods::runtime::rsf::mods::types::Vec3;
use rsf_host::mods::runtime::{
    Damage, DamageOutcome, Entity, HOOK_ENTITY_SPAWNED, HOOK_ENTITY_TAKE_DAMAGE, HOOK_PLAYER_CONNECTED, ModRuntime, Player,
};

fn hello_wasm() -> PathBuf {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/wasm32-wasip2/release/rsf_mod_hello.wasm");
    assert!(path.exists(), "missing {} — run `task mods`", path.display());
    path
}

fn runtime_with(mods: usize) -> ModRuntime {
    let mut rt = ModRuntime::new().unwrap_or_else(|e| panic!("runtime: {e:?}"));
    for _ in 0..mods {
        rt.load(&hello_wasm()).unwrap_or_else(|e| panic!("load: {e:?}"));
    }
    rt
}

fn player(name: &str) -> Player {
    Player { steam_id: 76561198000000001, name: name.into() }
}

#[test]
fn player_connected_queues_chat_and_spawn() {
    let mut rt = runtime_with(1);
    rt.on_player_connected(&player("alice"));
    let kinds: Vec<u32> = rt.commands().items().iter().map(|c| c.kind).collect();
    assert_eq!(kinds, [KIND_CHAT_TO, KIND_SPAWN_ENTITY]);
    let chat = rt.commands().items()[0];
    let text = &rt.commands().text()[chat.text_offset as usize..][..chat.text_len as usize];
    assert_eq!(text, b"welcome, alice");
    assert_eq!(chat.target, 76561198000000001);
}

#[test]
fn hooks_are_declared_and_spawn_closes_the_loop() {
    let mut rt = runtime_with(1);
    assert_eq!(rt.subscribed_hooks(), HOOK_PLAYER_CONNECTED | HOOK_ENTITY_SPAWNED | HOOK_ENTITY_TAKE_DAMAGE);
    let prefab = "assets/prefabs/deployable/woodenbox/woodbox_deployed.prefab".to_owned();
    rt.on_entity_spawned(&Entity { id: 42, prefab, pos: Vec3 { x: 1.0, y: 2.0, z: 3.0 } });
    let [log] = rt.commands().items() else { panic!("expected one log command") };
    assert_eq!(log.kind, KIND_LOG);
}

#[test]
fn faulted_mod_drops_out_of_subscriptions() {
    let mut rt = runtime_with(1);
    rt.on_player_connected(&player("boom"));
    assert_eq!(rt.subscribed_hooks(), 0);
}

#[test]
fn damage_results_combine_across_mods() {
    let mut rt = runtime_with(2);
    let env = rt.on_entity_take_damage(&Damage { victim: 1, attacker: None, amount: 10.0 });
    assert_eq!(env, DamageOutcome { cancelled: true, scale: 1.0 });
    let pvp = rt.on_entity_take_damage(&Damage { victim: 1, attacker: Some(2), amount: 10.0 });
    assert_eq!(pvp, DamageOutcome { cancelled: false, scale: 0.25 });
}

#[test]
fn trap_faults_only_that_mod() {
    let mut rt = runtime_with(1);
    rt.on_player_connected(&player("boom"));
    let reason = rt.fault(0).unwrap_or_default();
    assert!(reason.contains("unreachable"), "fault reason: {reason}");
    rt.on_player_connected(&player("alice"));
    assert!(rt.commands().items().is_empty(), "a faulted mod must be skipped");
}

#[test]
fn runaway_hook_is_interrupted_within_budget() {
    let mut rt = runtime_with(1);
    let start = Instant::now();
    rt.on_player_connected(&player("spin"));
    assert!(start.elapsed() < Duration::from_secs(1), "took {:?}", start.elapsed());
    let reason = rt.fault(0).unwrap_or_default();
    assert!(reason.contains("interrupt"), "fault reason: {reason}");
}

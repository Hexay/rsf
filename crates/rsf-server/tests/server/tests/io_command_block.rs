//! CommandBlock on the host (`crate::io::command_block`): a powered rising edge runs the set
//! command only while `commandblock.commands_enabled`, an RconOnly variable is refused from the
//! block, and the disk save carries the command (data/scenarios/command-block.txt on vanilla).

use std::time::Duration;

use serde_json::{Value, json};

use super::damage_fixture::{Fight, truth_files};
use crate::conn::convars::ConsoleVars;
use crate::entity::Networkable;
use crate::entity::save::SaveInfo;
use crate::io::command_block::Command;
use crate::io::with_io;
use crate::math::Vec3;
use crate::sim::Content;

const GEN: u32 = 0x7200_0011;
const BLOCK: u32 = 0x7200_0012;

const VARS: &str = r#"[
 {"fullName":"commandblock.commands_enabled","current":"False","type":"Boolean","flags":["ServerAdmin"],"variable":true},
 {"fullName":"ai.debugmovespacing","current":"2","type":"Single","flags":["ServerAdmin"],"variable":true},
 {"fullName":"profile.command_lagspike_threshold","current":"1","type":"Single","flags":["ServerAdmin","RconOnly"],"variable":true}]"#;

fn slot(main: bool) -> Value {
    json!({"type": "Electric", "mainPowerSlot": main, "rootConnectionsOnly": false, "niceName": "Power", "wireColour": "Gray", "lineThickness": 0.0})
}

fn content() -> Content {
    let mut files = truth_files();
    let mut e: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    let chain = |t: &str| json!([t, "IOEntity", "DecayEntity", "BaseCombatEntity", "BaseEntity"]);
    e.push(json!({"prefabID": GEN, "path": "assets/test/generator.prefab", "type": "ElectricGenerator", "typeChain": chain("ElectricGenerator"),
        "fields": {"ioType": "Electric", "electricAmount": 100.0, "inputs": [], "outputs": [slot(false), slot(false)]}}));
    e.push(json!({"prefabID": BLOCK, "path": "assets/test/command.block.prefab", "type": "CommandBlock", "typeChain": chain("CommandBlock"),
        "fields": {"ioType": "Electric", "inputs": [slot(true)], "outputs": [slot(false)]}}));
    files[1] = Value::Array(e).to_string();
    Content { truth: crate::truth::parse(&files).unwrap(), ..Default::default() }
}

fn var(f: &Fight, name: &str) -> String {
    f.h.sim.world().resource::<ConsoleVars>().get(name).unwrap().to_owned()
}

#[test]
fn a_rising_edge_runs_the_command_only_while_enabled() {
    let mut f = Fight::with(content());
    let w = f.h.sim.world_mut();
    w.insert_resource(ConsoleVars::from_json(VARS).unwrap());
    let at = Vec3::new(f.a_pos.x + 2.0, f.a_pos.y, f.a_pos.z);
    let one = Vec3::new(1.0, 1.0, 1.0);
    let spawn = |w: &mut bevy_ecs::world::World, id| {
        let e = crate::entity::spawn::spawn_prefab(w, id, at, Vec3::ZERO, one).unwrap();
        crate::lifecycle::server_init(w, e);
        e
    };
    let (generator, cb, cb2) = (spawn(w, GEN), spawn(w, BLOCK), spawn(w, BLOCK));
    w.entity_mut(cb).insert(Command { current: "ai.debugmovespacing 3".into(), last_player: 7 });
    w.entity_mut(cb2).insert(Command { current: "profile.command_lagspike_threshold 0.5".into(), last_player: 7 });
    let id = |w: &bevy_ecs::world::World, e| w.get::<Networkable>(e).unwrap().id.0;
    let (g, b, b2) = (id(w, generator), id(w, cb), id(w, cb2));
    with_io(w, |io| rsf_io::conn::connect_to(io, g, b, 0, 0));
    f.h.advance(Duration::from_millis(500));
    assert_eq!(var(&f, "ai.debugmovespacing"), "2", "disabled: no run");

    let w = f.h.sim.world_mut();
    w.resource_mut::<ConsoleVars>().set("commandblock.commands_enabled", "true");
    with_io(w, |io| rsf_io::conn::connect_to(io, g, b2, 1, 0));
    f.h.advance(Duration::from_millis(500));
    assert_eq!(var(&f, "ai.debugmovespacing"), "2", "already powered: no rising edge");
    assert_eq!(var(&f, "profile.command_lagspike_threshold"), "1", "RconOnly refused from a block");

    with_io(f.h.sim.world_mut(), |io| rsf_io::conn::disconnect(io, g, 0, false));
    f.h.advance(Duration::from_millis(500));
    with_io(f.h.sim.world_mut(), |io| rsf_io::conn::connect_to(io, g, b, 0, 0));
    f.h.advance(Duration::from_millis(500));
    assert_eq!(var(&f, "ai.debugmovespacing"), "3", "enabled rising edge runs it");

    let msg = crate::entity::save::save(f.h.sim.world_mut(), cb, SaveInfo::disk(0.0, 0)).unwrap();
    let saved = msg.command_block.expect("commandBlock");
    assert_eq!((saved.current_command.as_deref(), saved.last_player_id), (Some("ai.debugmovespacing 3"), 7));
}

/// data/scenarios/io-reconnect.txt: a generator wired after the first one's kill powers the block.
#[test]
fn a_generator_wired_after_a_kill_powers_the_block() {
    let mut f = Fight::with(content());
    let w = f.h.sim.world_mut();
    w.insert_resource(ConsoleVars::from_json(VARS).unwrap());
    w.resource_mut::<ConsoleVars>().set("commandblock.commands_enabled", "true");
    let at = Vec3::new(f.a_pos.x + 2.0, f.a_pos.y, f.a_pos.z);
    let one = Vec3::new(1.0, 1.0, 1.0);
    let spawn = |w: &mut bevy_ecs::world::World, id| {
        let e = crate::entity::spawn::spawn_prefab(w, id, at, Vec3::ZERO, one).unwrap();
        crate::lifecycle::server_init(w, e);
        e
    };
    let (generator, cb) = (spawn(w, GEN), spawn(w, BLOCK));
    w.entity_mut(cb).insert(Command { current: "ai.debugmovespacing 3".into(), last_player: 7 });
    let id = |w: &bevy_ecs::world::World, e| w.get::<Networkable>(e).unwrap().id.0;
    let (g, b) = (id(w, generator), id(w, cb));
    with_io(w, |io| rsf_io::conn::connect_to(io, g, b, 0, 0));
    f.h.advance(Duration::from_millis(500));
    assert_eq!(var(&f, "ai.debugmovespacing"), "3", "first rising edge");
    f.h.sim.world_mut().resource_mut::<ConsoleVars>().set("ai.debugmovespacing", "2");

    crate::entity::kill::kill(f.h.sim.world_mut(), generator);
    f.h.advance(Duration::from_millis(500));
    let w = f.h.sim.world_mut();
    let g2 = spawn(w, GEN);
    let g2 = id(w, g2);
    with_io(w, |io| rsf_io::conn::connect_to(io, g2, b, 0, 0));
    f.h.advance(Duration::from_millis(500));
    assert_eq!(var(&f, "ai.debugmovespacing"), "3", "the new generator's rising edge runs it");
}

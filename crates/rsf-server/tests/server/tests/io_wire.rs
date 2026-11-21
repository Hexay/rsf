//! IO entities in the server (`crate::io`): a generator wired to a light powers it through the
//! frame's queue, the light's flags reach the entity and its viewers, saves carry the wire, a kill
//! unpowers the far end and a generator wired after it powers it again (data/scenarios/io-reconnect.txt).

use std::time::Duration;

use serde_json::{Value, json};

use super::damage_fixture::{Fight, truth_files};
use crate::base::flags::{ON, RESERVED8};
use crate::deployable::ctx;
use crate::entity::Networkable;
use crate::entity::save::SaveInfo;
use crate::io::with_io;
use crate::math::Vec3;
use crate::sim::Content;

const GEN: u32 = 0x7200_0001;
const LIGHT: u32 = 0x7200_0002;

fn slot(main: bool) -> Value {
    json!({"type": "Electric", "mainPowerSlot": main, "rootConnectionsOnly": false, "niceName": "Power", "wireColour": "Gray", "lineThickness": 0.0})
}

fn content() -> Content {
    let mut files = truth_files();
    let mut e: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    let chain = |t: &str| json!([t, "IOEntity", "DecayEntity", "BaseCombatEntity", "BaseEntity"]);
    e.push(json!({"prefabID": GEN, "path": "assets/test/generator.prefab", "type": "ElectricGenerator", "typeChain": chain("ElectricGenerator"),
        "fields": {"ioType": "Electric", "electricAmount": 100.0, "inputs": [], "outputs": [slot(false), slot(false)]}}));
    e.push(json!({"prefabID": LIGHT, "path": "assets/test/light.prefab", "type": "SimpleLight", "typeChain": chain("SimpleLight"),
        "fields": {"ioType": "Electric", "powerConsumption": 1, "inputs": [slot(true)], "outputs": []}}));
    files[1] = Value::Array(e).to_string();
    Content { truth: crate::truth::parse(&files).unwrap(), ..Default::default() }
}

#[test]
fn a_wired_generator_lights_the_light_and_a_kill_unpowers_it() {
    let mut f = Fight::with(content());
    let w = f.h.sim.world_mut();
    let at = Vec3::new(f.a_pos.x + 2.0, f.a_pos.y, f.a_pos.z);
    let one = Vec3::new(1.0, 1.0, 1.0);
    let generator =crate::entity::spawn::spawn_prefab(w, GEN, at, Vec3::ZERO, one).unwrap();
    crate::lifecycle::server_init(w, generator);
    let light = crate::entity::spawn::spawn_prefab(w, LIGHT, at, Vec3::ZERO, one).unwrap();
    crate::lifecycle::server_init(w, light);
    let (g, l) = (w.get::<Networkable>(generator).unwrap().id.0, w.get::<Networkable>(light).unwrap().id.0);
    with_io(w, |io| rsf_io::conn::connect_to(io, g, l, 0, 0));
    f.h.advance(Duration::from_millis(500));

    let w = f.h.sim.world_mut();
    assert_eq!(ctx::flags(w, light) & (ON | RESERVED8), ON | RESERVED8, "light on and powered");
    let msg = crate::entity::save::save(w, generator, SaveInfo::disk(0.0, 0)).unwrap();
    let out = &msg.io_entity.as_ref().expect("ioEntity").outputs[0];
    assert_eq!((out.connected_id.0, out.connected_to_slot, out.in_use), (l, 0, true));

    crate::entity::kill::kill(w, generator);
    f.h.advance(Duration::from_millis(500));
    let w = f.h.sim.world_mut();
    assert_eq!(ctx::flags(w, light) & (ON | RESERVED8), 0, "unpowered after the generator's kill");

    let g2 = crate::entity::spawn::spawn_prefab(w, GEN, at, Vec3::ZERO, one).unwrap();
    crate::lifecycle::server_init(w, g2);
    let g2id = w.get::<Networkable>(g2).unwrap().id.0;
    with_io(w, |io| rsf_io::conn::connect_to(io, g2id, l, 0, 0));
    f.h.advance(Duration::from_millis(500));
    let w = f.h.sim.world_mut();
    assert_eq!(ctx::flags(w, light) & (ON | RESERVED8), ON | RESERVED8, "a generator wired after the kill powers it");
}

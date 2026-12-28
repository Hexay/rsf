//! WaterWell.RPC_Pump through its RPC: the pumping flag, the calories, the water a second later, both flags off again.

use std::time::Duration;

use serde_json::json;

use super::blueprints::{Extra, Lab, content};
use super::harness::Harness;
use crate::base::flags::{RESERVED3, RESERVED4};
use crate::deployable::ctx;
use crate::metabolism::Metabolism;

const WELL: u32 = 0x7200_0022;

fn lab() -> Lab {
    let extra = Extra {
        prefabs: vec![json!({"prefabID": WELL, "path": "assets/test/well.prefab", "type": "WaterWell",
            "typeChain": ["WaterWell", "LiquidContainer", "ContainerIOEntity", "IOEntity", "DecayEntity", "BaseCombatEntity", "BaseEntity"],
            "fields": {"ioType": "Electric", "inputs": [], "outputs": [], "caloriesPerPump": 1.0, "pressurePerPump": 0.2,
                "waterPerPump": 100, "defaultLiquid": "item:water", "maxStackSize": 5000}})],
        ..Default::default()
    };
    Lab::joined(Harness::with_content(|_| {}, content(&extra)))
}

fn water(l: &mut Lab, e: bevy_ecs::prelude::Entity) -> i32 {
    let w = l.c.h.sim.world_mut();
    let id = crate::io::node_id(w, e).unwrap();
    crate::io::with_io(w, |io| rsf_io::liquid::get_liquid_count(io, id))
}

#[test]
fn a_pump_costs_calories_and_yields_water() {
    let mut l = lab();
    let e = l.spawn(WELL, 1.5);
    let me = l.player;
    let calories = |l: &Lab| l.c.h.sim.world().get::<Metabolism>(me).unwrap().calories.value;
    let flags = |l: &Lab| (ctx::has(l.c.h.sim.world(), e, RESERVED4), ctx::has(l.c.h.sim.world(), e, RESERVED3));
    let before = calories(&l);
    l.call(e, "WaterWell.RPC_Pump", vec![]);
    l.c.h.advance(Duration::from_millis(100));
    assert_eq!(flags(&l), (true, false));
    let after = calories(&l);
    assert!((0.9..1.1).contains(&(before - after)), "{before} -> {after}");
    l.call(e, "WaterWell.RPC_Pump", vec![]);
    l.c.h.advance(Duration::from_millis(100));
    assert!(after - calories(&l) < 0.5, "a second pump waits for the first");
    assert_eq!(water(&mut l, e), 0);
    l.c.h.advance(Duration::from_millis(1100));
    assert_eq!((water(&mut l, e), flags(&l)), (100, (true, true)));
    l.c.h.advance(Duration::from_millis(1200));
    assert_eq!(flags(&l), (false, false));
}

#[test]
fn a_starving_player_cannot_pump() {
    let mut l = lab();
    let e = l.spawn(WELL, 1.5);
    let me = l.player;
    l.c.h.sim.world_mut().get_mut::<Metabolism>(me).unwrap().calories.value = 0.5;
    l.call(e, "WaterWell.RPC_Pump", vec![]);
    l.c.h.advance(Duration::from_millis(100));
    assert!(!ctx::has(l.c.h.sim.world(), e, RESERVED4));
}

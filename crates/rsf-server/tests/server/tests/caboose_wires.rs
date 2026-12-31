//! A caboose's own wires: generator → two light switches → XOR switch, so either switch turns its light over.

use bevy_ecs::prelude::Entity;

use super::train_couple::wagon_of;
use super::train_drive::{Driver, in_cab};
use crate::base::flags::RESERVED8;
use crate::children::parented_children;
use crate::deployable::ctx;
use crate::entity::Transform;
use crate::entity::bounds::world_frame;

const CABOOSE: &str = "assets/content/vehicles/trains/caboose/traincaboose.entity.prefab";
const SECOND: std::time::Duration = std::time::Duration::from_millis(50);

fn flips(d: &mut Driver, switch: Entity, on: bool) {
    let player = d.player;
    let w = d.h.sim.world_mut();
    let beside = world_frame(w, switch).0;
    w.get_mut::<Transform>(player).unwrap().position = beside.into();
    let name_id = w.resource::<crate::truth::StringPool>().get("RPC_Switch");
    let m = rsf_net::RpcMessage { entity: ctx::net_id(w, switch), name_id, args: vec![u8::from(on)] };
    d.h.send(1, rsf_net::Payload::encode(&m).unwrap());
    waits(d);
}

fn waits(d: &mut Driver) {
    for _ in 0..40 {
        d.h.advance(SECOND);
    }
}

#[test]
#[ignore = "needs out/m2-26139947 and out/truth/26139947"]
fn either_of_a_cabooses_switches_turns_its_light() {
    let mut d = in_cab(false, 30, 5.0, true);
    let caboose = wagon_of(&mut d, CABOOSE, 40.0, true);
    waits(&mut d);
    let w = d.h.sim.world_mut();
    let kids = parented_children(w, caboose);
    let of = |class: &str| kids.iter().copied().filter(|&k| ctx::is(w, k, class)).collect::<Vec<_>>();
    let (switches, light) = (of("ElectricSwitch"), of("XORSwitch")[0]);
    assert_eq!(switches.len(), 2);
    let lit = |d: &Driver| ctx::has(d.h.sim.world(), light, RESERVED8);
    let states = [(0, true, true), (0, false, false), (1, true, true)];
    assert!(switches.iter().all(|&s| ctx::has(d.h.sim.world(), s, RESERVED8)), "the generator feeds no switch");
    for (i, on, want) in states {
        flips(&mut d, switches[i], on);
        assert_eq!(lit(&d), want, "switch {i} to {on}");
    }
}

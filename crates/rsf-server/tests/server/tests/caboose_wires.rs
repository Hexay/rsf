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
fn a_cabooses_switches_go_off_once_its_players_have_left() {
    use crate::entity::invoke_handler::InvokeHandler;
    const CHECK: &str = "NoPlayersIOReset.Check";
    let mut d = in_cab(false, 30, 5.0, true);
    let there = wagon_of(&mut d, CABOOSE, 80.0, true);
    crate::determinism::start::install_free(d.h.sim.world_mut());
    let caboose = wagon_of(&mut d, CABOOSE, 40.0, true);
    let handler = d.h.sim.world().resource::<InvokeHandler>();
    assert!(handler.is_invoking(there, CHECK), "the one there from the start");
    let queued: Vec<_> = handler.queued().iter().filter(|a| a.key.sender.entity() == Some(caboose)).map(|a| (a.key.method, a.initial, a.repeat, a.random)).collect();
    println!("measured caboose: queued {queued:?}");
    assert_eq!(queued[0], (CHECK, 180.0, 180.0, 18.0), "its OnEnable is before its ServerInit");
    waits(&mut d);
    let w = d.h.sim.world_mut();
    let switches: Vec<Entity> = parented_children(w, caboose).into_iter().filter(|&k| ctx::is(w, k, "ElectricSwitch")).collect();
    for &s in &switches {
        flips(&mut d, s, true);
    }
    let on = |w: &bevy_ecs::prelude::World| switches.iter().map(|&s| ctx::has(w, s, crate::base::flags::ON)).collect::<Vec<_>>();
    let player = d.player;
    let w = d.h.sim.world_mut();
    let at = w.get::<Transform>(caboose).unwrap().position;
    for (away, want) in [(49.0, [true; 2]), (51.0, [false; 2])] {
        w.get_mut::<Transform>(player).unwrap().position = crate::math::Vec3::new(at.x, at.y + away, at.z);
        crate::io::no_players_reset::check(w, caboose);
        assert_eq!(on(w), want, "its player {away} m away");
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

//! A submarine killed around a player who stands in it (regress parent-balloon at 74.69 s): its `TriggerParent` puts them
//! where a rider would get off, if another entity holds them (`parent::host_gone`).

use std::time::Duration;

use rsf_net::{Packet, TickStream};
use rsf_proto::generated::global::{InputMessage, ModelState, PlayerTick};

use super::damage_fixture::player;
use super::harness::{A_ID, Harness, packets};
use super::physx_player_boat::one_scene;
use crate::entity::Transform;
use crate::entity::player::model_flags::ON_GROUND;
use crate::math::Vec3;
use crate::net::NetCommand;

const TICK: Duration = Duration::from_micros(62_500);
const SUBMARINE: &str = "assets/content/vehicles/submarine/submarinesolo.entity.prefab";
/// Holds the player: a submarine's own layers aren't in `IsClipping`'s mask.
const CHEST: &str = "assets/prefabs/deployable/large wood storage/box.wooden.large.prefab";
/// Gentle ground.
const LAND: [f32; 2] = [13.0, -123.0];

fn stand(stream: &mut TickStream, at: Vec3) -> Vec<u8> {
    let t = PlayerTick {
        input_state: Some(Box::new(InputMessage { aim_angles: Vec3::ZERO.proto(), ..Default::default() })),
        position: at.proto(),
        model_state: Some(Box::new(ModelState { flags: ON_GROUND, ..Default::default() })),
        eye_pos: Vec3::new(at.x, at.y + 1.5, at.z).proto(),
        delta_ms: 62,
        ..Default::default()
    };
    stream.encode(&t).unwrap()
}

/// How many `name` calls `out` holds for the player.
fn calls(h: &Harness, out: &[NetCommand], name: &str) -> usize {
    let id = h.sim.world().resource::<crate::truth::StringPool>().get(name);
    packets(out, 1).iter().filter(|p| matches!(p, Packet::RpcMessage(r) if r.name_id == id)).count()
}

fn killed_around_a_player(physx: bool) {
    let _lock = one_scene();
    let mut sim = super::player_water::boot_with(|c| {
        c.physx = physx;
        c.determ.start_follows = true;
    });
    let w = sim.world_mut();
    crate::determinism::start::install_free(w);
    let [prefab, chest] = [SUBMARINE, CHEST].map(|p| w.resource::<crate::truth::Prefabs>().id_of(p).unwrap());
    let y = w.resource::<crate::world::WorldInfo>().height.height(LAND[0], LAND[1]);
    let at = Vec3::new(LAND[0], y, LAND[1]);
    let mut h = Harness::from_sim(sim);
    h.join(1, A_ID);
    let p = player(&h, 1);
    h.sim.world_mut().get_mut::<Transform>(p).unwrap().position = at;
    let mut stream = h.wake(1, at).0;
    let mut hold = |h: &mut Harness, at: Vec3, ticks: u32| {
        let mut out = Vec::new();
        for _ in 0..ticks {
            let t = stand(&mut stream, at);
            out.extend(h.send(1, t));
            out.extend(h.advance(TICK));
        }
        out
    };
    hold(&mut h, at, 16);
    let mut spawn = |id: u32, x: f32| crate::entity::spawn::create_entity(h.sim.world_mut(), id, Vec3::new(at.x + x, at.y, at.z), Vec3::ZERO).unwrap();
    let one = spawn(prefab, 0.0);
    spawn(chest, 0.7);
    // one step: with PhysX the chest throws the submarine off the player soon after
    let settled = hold(&mut h, at, 1);
    assert_eq!(calls(&h, &settled, "ForcePositionTo"), 0, "moved before the kill");
    crate::entity::kill::kill(h.sim.world_mut(), one);
    let to = h.sim.world().get::<Transform>(p).unwrap().position;
    let out = h.advance(TICK);
    println!("measured kill, physx {physx}: from {at:?} to {to:?}");
    assert_eq!(calls(&h, &out, "ForcePositionTo"), 1, "still at {to:?}");
    assert!((to.y - at.y).hypot(to.x - at.x).hypot(to.z - at.z) > 0.5, "not moved: {to:?}");
    let after = hold(&mut h, to, 8);
    assert_eq!(calls(&h, &after, "ForcePositionToParentOffset"), 0, "the player's own ticks are refused");
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_killed_submarine_puts_out_the_player_in_it() {
    killed_around_a_player(false);
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_killed_submarine_puts_out_the_player_in_it_with_physx() {
    killed_around_a_player(true);
}

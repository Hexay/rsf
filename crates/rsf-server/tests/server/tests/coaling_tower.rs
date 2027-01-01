//! A player at the coaling tower's buttons: the wagon beside the unloading point is drawn under it, then emptied into the hopper.

use bevy_ecs::prelude::Entity;

use super::train_couple::{apart, at, wagon_of};
use super::train_drive::{Driver, in_cab};
use crate::base::flags::{BUSY, RESERVED3, RESERVED4, RESERVED5, RESERVED8};
use crate::deployable::ctx;
use crate::entity::bounds::world_frame;
use crate::entity::{Networkable, Transform};
use crate::math::Vec3;
use crate::math::unity as u;

const ORE: &str = "assets/content/vehicles/trains/wagons/trainwagonunloadable.entity.prefab";
const TOWER: &str = "assets/scenes/prefabs/trainyard/coaling_tower_mechanism.entity.prefab";
const STEP: std::time::Duration = std::time::Duration::from_millis(50);
/// The unloading point from the tower's origin.
const POINT: [f32; 3] = [-7.75, 0.0, -0.125];

/// A powered tower whose unloading point is `ahead` of the wagon.
pub(super) fn tower_at(d: &mut Driver, wagon: Entity, ahead: f32) -> Entity {
    let w = d.h.sim.world_mut();
    let (pos, rot) = world_frame(w, wagon);
    let p = pos + u::rotate(rot, rsf_physics::v3(0.0, 0.0, ahead)) - u::rotate(rot, rsf_physics::v3(POINT[0], POINT[1], POINT[2]));
    let prefab = w.resource::<crate::truth::Prefabs>().id_of(TOWER).expect("the tower's prefab");
    let tower = crate::entity::spawn::create_entity(w, prefab, Vec3::new(p.x, p.y, p.z), u::euler_angles(rot).into()).expect("a tower");
    ctx::set_local(w, tower, RESERVED8, true);
    tower
}

/// The player's RPC from beside the tower: between steps it goes back to where its client says it stands.
pub(super) fn press(d: &mut Driver, tower: Entity, rpc: &str) {
    let (beside, player) = (at(d, tower), d.player);
    let w = d.h.sim.world_mut();
    w.get_mut::<Transform>(player).unwrap().position = beside;
    let name_id = w.resource::<crate::truth::StringPool>().get(rpc);
    let m = rsf_net::RpcMessage { entity: ctx::net_id(w, tower), name_id, args: vec![] };
    d.h.send(1, rsf_net::Payload::encode(&m).unwrap());
}

/// Steps until `done`; the steps it took.
pub(super) fn until(d: &mut Driver, most: u32, what: &str, done: impl Fn(&Driver) -> bool) -> u32 {
    for n in 0..most {
        if done(d) {
            return n;
        }
        d.h.advance(STEP);
    }
    panic!("not after {most} steps: {what}");
}

fn held(d: &Driver, storage: Entity) -> i32 {
    crate::loot::source::get(d.h.sim.world(), None, storage).map_or(0, |c| c.items.iter().map(|i| i.amount).sum())
}

fn child(d: &mut Driver, of: Entity, class: &str) -> Entity {
    let w = d.h.sim.world_mut();
    let kids = crate::children::children_of(w, of);
    kids.into_iter().find(|&c| w.get::<Networkable>(c).is_some() && ctx::is(w, c, class)).expect("a child")
}

#[test]
#[ignore = "needs out/m2-26139947 and out/truth/26139947"]
fn a_player_draws_a_wagon_under_the_tower_and_empties_it() {
    let mut d = in_cab(false, 30, 5.0, true);
    let wagon = wagon_of(&mut d, ORE, 40.0, true);
    let tower = tower_at(&mut d, wagon, 6.0);
    for _ in 0..20 {
        d.h.advance(STEP);
    }
    let on = |d: &Driver, flag: i32| ctx::has(d.h.sim.world(), tower, flag);
    assert!(!on(&d, RESERVED5), "lined up from 6 m");

    let stood = at(&d, wagon);
    press(&mut d, tower, "RPC_Next");
    assert!(on(&d, RESERVED3) && !on(&d, RESERVED4), "the wagon isn't drawn on");
    let steps = until(&mut d, 1500, "the shunt ends", |d| !ctx::has(d.h.sim.world(), tower, RESERVED3));
    let moved = apart(stood, at(&d, wagon));
    println!("measured shunt: {moved} m in {steps} steps");
    assert!((moved - 6.0).abs() < 0.3, "moved {moved} m");
    until(&mut d, 20, "lined up", |d| ctx::has(d.h.sim.world(), tower, RESERVED5));

    let hold = child(&mut d, wagon, "StorageContainer");
    let hopper = child(&mut d, tower, "OreHopper");
    let load = held(&d, hold);
    assert!(load > 0 && held(&d, hopper) == 0);
    press(&mut d, tower, "RPC_Unload");
    assert!(on(&d, BUSY), "not unloading");
    until(&mut d, 200, "the first tenth", |d| held(d, hopper) > 0);
    println!("measured first tenth: {} of {load}", held(&d, hopper));
    assert_eq!(held(&d, hopper) + held(&d, hold), load);
    until(&mut d, 3000, "empty", |d| !ctx::has(d.h.sim.world(), tower, BUSY));
    assert_eq!((held(&d, hold), held(&d, hopper)), (0, load));

    let info = crate::entity::save::SaveInfo::disk(0.0, 0);
    let saved = |e: Entity| crate::entity::save::save(d.h.sim.world(), e, info).unwrap();
    let t = saved(tower).coaling_tower.expect("coalingTower");
    let id = |e: Entity| ctx::net_id(d.h.sim.world(), e);
    assert_eq!((t.ore_storage_id.0, t.active_unloadable_id.0), (id(hopper), id(wagon)));
    assert_eq!(saved(wagon).base_train.unwrap().loot_type_index, -1);
    assert!(saved(hopper).simple_int.unwrap().value > 0);
}

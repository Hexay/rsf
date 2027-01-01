//! A station deployed from the steering wheel, and the one station a player may have.

use bevy_ecs::prelude::Entity;

use super::boat_block::{BOAT, STATION, SPOT, lab};
use super::boat_drive::{Finished, finished};
use super::boat_edit::{ask, stand};
use super::building::aim;
use super::building_harness::*;
use crate::base::flags::ON;
use crate::building::{BuildingDefs, Placed};
use crate::deployable::ctx;
use crate::entity::bounds::position;

const ITEM: i32 = 7003;

fn deploys(b: &mut Builder) {
    b.h.sim.world_mut().resource_mut::<BuildingDefs>().item_deployables.insert(ITEM, STATION);
}

fn owner_id(b: &Builder, station: Entity) -> u64 {
    let saved = crate::entity::save::save(b.h.sim.world(), station, crate::entity::save::SaveInfo::disk(0.0, 0));
    saved.and_then(|m| m.boat_building_station).map_or(0, |m| m.owner_id)
}

/// The boat past its cooldown, its passenger on the deck with a station item.
fn aboard() -> Finished {
    let mut f = finished();
    let b = &mut f.b;
    deploys(b);
    b.give_main("boatbuildingstation", 1);
    b.h.advance(std::time::Duration::from_secs(6));
    stand(b, f.wheel, rsf_physics::v3(0.0, 0.8, 1.0));
    let player = b.player();
    crate::parent::set_parent(b.h.sim.world_mut(), player, Some(f.boat));
    f
}

fn wheel_rpc(b: &mut Builder, wheel: Entity) -> Vec<String> {
    commands(&wheel_sends(b, wheel, "SteeringWheel.RequestDeployAndEditBoat"))
}

fn wheel_sends(b: &mut Builder, wheel: Entity, key: &str) -> Vec<rsf_net::Packet> {
    let name_id = *crate::rpc_surface::by_id().iter().find(|(_, d)| d.iter().any(|d| d.key == key)).unwrap().0;
    let m = rsf_net::RpcMessage { entity: ctx::net_id(b.h.sim.world(), wheel), name_id, args: vec![] };
    let out = b.h.send(1, rsf_net::Payload::encode(&m).unwrap());
    super::harness::packets(&out, 1)
}

#[test]
fn a_boat_finished_from_the_wheel_gives_the_station_back() {
    let Finished { mut b, station, hull, wheel, .. } = aboard();
    crate::entity::kill::kill(b.h.sim.world_mut(), station);
    wheel_rpc(&mut b, wheel);
    assert_eq!((b.spawned(STATION).len(), b.spawned(BOAT).len(), b.amount(ITEM)), (1, 0, 0), "in edit mode");
    let new = b.spawned(STATION)[0].1;
    super::boat_block::add_area(b.h.sim.world(), new);
    b.h.advance(std::time::Duration::from_secs(6));

    let sent = wheel_sends(&mut b, wheel, "SteeringWheel.RequestFinishBuildingFromWheel");
    assert!(b.spawned(STATION).is_empty(), "the station is taken down");
    let boat = b.spawned(BOAT)[0].1;
    assert_eq!(crate::children::parent_of(b.h.sim.world(), hull), Some(boat));
    assert_eq!(b.amount(ITEM), 1);
    let told = commands(&sent);
    assert!(told.contains(&format!("note.inv \"{ITEM}\" \"1\" \"\" \"2\"")), "{told:?}");
    let me = b.player();
    let w = b.h.sim.world();
    let inv = w.get::<crate::entity::inventory::PlayerInventory>(me).unwrap();
    let item = inv.containers.0.iter().flat_map(|c| &c.items).find(|i| i.itemid == ITEM).unwrap();
    assert_eq!(item.ownership.as_ref().unwrap()[0].reason.as_deref(), Some("ownership.pick_up"));
}

#[test]
fn a_station_deployed_from_the_wheel_takes_the_boat_into_edit_mode() {
    let Finished { mut b, station, hull, wheel, .. } = aboard();
    let old = position(b.h.sim.world(), station).unwrap();
    let sent = wheel_rpc(&mut b, wheel);
    assert!(sent.contains(&format!("note.inv \"{ITEM}\" \"-1\"")), "{sent:?}");
    assert_eq!(b.amount(ITEM), 0);
    let me = b.player();
    let listed = b.h.sim.world().get::<crate::entity::inventory::PlayerInventory>(me).unwrap().containers.0.iter().flat_map(|c| &c.items).any(|i| i.itemid == ITEM);
    assert!(!listed, "Take ends in DoRemoves: the used-up item is out of its slot now");
    let new = b.spawned(STATION).into_iter().map(|(_, e)| e).find(|&e| e != station).expect("a second station");
    let w = b.h.sim.world();
    assert!(ctx::has(w, new, ON), "in edit mode");
    // a boat that has not moved gets the station back where the first one was, at the sea's level
    let at = position(w, new).unwrap();
    assert!((at.x - old.x).abs() < 1e-3 && (at.z - old.z).abs() < 1e-3, "{at:?} {old:?}");
    assert!(b.spawned(BOAT).is_empty());
    assert_eq!(crate::children::parent_of(w, hull), None);
    let me = ctx::userid(w, b.player());
    assert_eq!((owner_id(&b, new), w.get::<Placed>(new).unwrap().owner), (me, me));
    assert_eq!(b.spawned(STATION).len(), 2, "the first station is nobody's");
}

#[test]
fn a_boat_on_cooldown_or_without_the_item_is_not_deployed_round() {
    let Finished { mut b, boat, wheel, .. } = aboard();
    ctx::set_local(b.h.sim.world_mut(), boat, crate::base::flags::BUSY, true);
    let sent = wheel_rpc(&mut b, wheel);
    let toast = r#"gametip.showtoast_translated "5" "playerboat_cooldown_phrase" "Deploy & Edit is on cooldown." "False""#;
    assert!(sent.iter().any(|c| c == toast), "{sent:?}");
    ctx::set_local(b.h.sim.world_mut(), boat, crate::base::flags::BUSY, false);

    let player = b.player();
    drop(crate::building::pay::take(b.h.sim.world_mut(), player, ITEM, 1));
    b.h.advance(std::time::Duration::from_secs(1));
    ask(&mut b, wheel, "SteeringWheel.RequestDeployAndEditBoat");
    assert_eq!((b.spawned(STATION).len(), b.spawned(BOAT).len()), (1, 1));
}

#[test]
fn a_place_blocked_by_something_not_of_the_boat_is_refused_with_a_toast() {
    let Finished { mut b, station, wheel, .. } = aboard();
    // the first station's own collider stands where the new one would: not the boat's, so not ignored
    let mut defs = b.h.sim.world_mut().resource_mut::<BuildingDefs>();
    let mut c = (*defs.constructions[&STATION]).clone();
    c.volumes.push(crate::building::defs::DeployVolume {
        layers: 1 << 8,
        shape: crate::building::defs::VolumeShape::Sphere { center: rsf_physics::v3(0.0, 0.5, 0.0), radius: 0.4 },
        position: rsf_physics::Vec3::ZERO,
        rotation: rsf_physics::Quat::IDENTITY,
        ignore: 0,
        include_list: false,
        entity_list: Vec::new(),
        entity_groups: Vec::new(),
    });
    defs.constructions.insert(STATION, std::sync::Arc::new(c));
    let sent = wheel_rpc(&mut b, wheel);
    let phrase = "playerboat_invalid_deploy_location_phrase";
    assert!(sent.iter().any(|c| c.contains(phrase)), "{sent:?}");
    assert_eq!(b.spawned(STATION), [(ctx::net_id(b.h.sim.world(), station), station)]);
    assert_eq!(b.amount(ITEM), 1);
}

#[test]
fn a_players_second_station_takes_the_first_away() {
    let (mut b, first) = lab(true);
    deploys(&mut b);
    for n in [1, 2] {
        let held = b.hold("boatbuildingstation");
        let m = aim(&b, STATION, SPOT, rsf_physics::v3(0.0, 1.0, 0.0), 0.0);
        let ps = b.place(held, &m);
        let mine: Vec<Entity> = b.spawned(STATION).into_iter().map(|(_, e)| e).filter(|&e| e != first).collect();
        assert_eq!(mine.len(), 1, "after placement {n}: {:?}", commands(&ps));
        assert_eq!(owner_id(&b, mine[0]), ctx::userid(b.h.sim.world(), b.player()));
    }
    assert!(b.h.sim.world().get_entity(first).is_ok(), "nobody's station stays");
}

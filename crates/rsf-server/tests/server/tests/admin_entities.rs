//! An admin's commands on containers, items and entities by id, through their console: the replies and what changes.

use bevy_ecs::prelude::*;
use rsf_net::{ConsoleCommandC2S, Packet, Payload};
use rsf_physics::library::{ColliderLibrary, Part, PartShape};

use super::base_fixture::*;
use super::base_harness::*;
use super::building::id_of;
use super::building_harness::*;
use super::harness::packets;
use super::privilege::{cupboard, entity};
use crate::base::flags::{self, LOCKED};
use crate::entity::world_item::WorldItem;
use crate::loot::LootInventory;
use crate::net::ConnId;

/// An admin beside a wooden box they put on their foundation: (its id, its entity).
fn boxed() -> (Builder, u64, Entity) {
    let (mut b, f) = base(1.5, 0.0, 50);
    crate::conn::connection_mut(b.h.sim.world_mut(), ConnId(1)).unwrap().auth_level = 2;
    let (bx, _) = deploy(&mut b, &f, "box.wooden", WOODBOX, origin_offset());
    let id = id_of(&bx);
    let e = entity(&b, id).unwrap();
    let mut library = ColliderLibrary::default();
    let shape = PartShape::Box { center: rsf_physics::v3(0.0, 0.25, 0.0), size: rsf_physics::v3(1.0, 0.5, 1.0) };
    library.insert_prefab(WOODBOX, vec![Part { layer: rsf_physics::layers::layer::DEPLOYED, exclude_layers: 0, chain: vec![], shape }]);
    let w = b.h.sim.world_mut();
    w.resource_mut::<crate::physics::Physics>().library = std::sync::Arc::new(library);
    crate::entity::colliders::add_colliders(w, e);
    (b, id, e)
}

fn run(b: &mut Builder, line: &str) -> Vec<String> {
    let out = b.h.send(1, ConsoleCommandC2S(line.into()).encode().unwrap());
    packets(&out, 1).into_iter().filter_map(|p| if let Packet::ConsoleMessage(m) = p { Some(m.0) } else { None }).collect()
}

fn look(b: &mut Builder, e: Entity, away: bool) {
    let player = b.player();
    let w = b.h.sim.world_mut();
    let at: rsf_physics::Vec3 = w.get::<crate::entity::Transform>(e).unwrap().position.into();
    let (eyes, _) = crate::entity::player_eyes::head_ray(w, player);
    let dir = at + rsf_physics::v3(0.0, 0.2, 0.0) - eyes;
    let dir = if away { rsf_physics::Vec3::UP } else { dir };
    crate::entity::player_eyes::set_rotation(w, player, crate::math::unity::look_rotation(dir, rsf_physics::Vec3::UP));
}

fn items(b: &Builder, e: Entity) -> usize {
    b.h.sim.world().get::<LootInventory>(e).unwrap().0.items.len()
}

#[test]
fn fillcontainer_fills_the_box_looked_at_and_clearcontainer_empties_it() {
    let (mut b, id, e) = boxed();
    look(&mut b, e, true);
    assert_eq!(run(&mut b, "fillcontainer"), ["Not looking at a container."]);
    look(&mut b, e, false);
    assert_eq!(run(&mut b, "fillcontainer nope"), ["'nope' is not a valid item category!"]);
    let filled = run(&mut b, "fillcontainer");
    let all = format!("Filled woodbox_deployed[{id}].");
    let some = format!("Tried to fill woodbox_deployed[{id}], but it couldn't accept some or all of the items.");
    assert!(filled == [all] || filled == [some], "{filled:?}");
    assert!(items(&b, e) > 0);
    assert_eq!(run(&mut b, "clearcontainer"), [format!("Cleared woodbox_deployed[{id}].")]);
    assert_eq!(items(&b, e), 0);
}

#[test]
fn the_radius_commands_reach_the_box_without_a_look() {
    let (mut b, id, e) = boxed();
    assert_eq!(run(&mut b, "fillcontainer_radius"), ["Usage: fillcontainer_radius <radius> <optional: category>"]);
    assert_eq!(run(&mut b, "clearcontainer_radius"), ["Usage: clearContainer_radius <radius>"]);
    let filled = run(&mut b, "fillcontainer_radius 5");
    assert!(filled[0].contains(&format!("woodbox_deployed[{id}]")) && filled[0].ends_with('\n'), "{filled:?}");
    assert!(items(&b, e) > 0);
    let cleared = run(&mut b, "clearcontainer_radius 5");
    assert_eq!(cleared, [format!("Emptied woodbox_deployed[{id}].\n")]);
    assert_eq!(items(&b, e), 0);
}

#[test]
fn spawnitem_drops_the_named_item_at_the_position() {
    let (mut b, _, _) = boxed();
    assert_eq!(run(&mut b, "entity.spawnitem"), ["No entity name provided"]);
    assert_eq!(run(&mut b, "entity.spawnitem nosuchthing 1,20,2"), ["Entity type not found"]);
    let several = run(&mut b, "entity.spawnitem o 1,20,2");
    assert!(several[0].starts_with("Unknown entity - could be:\n\n"), "{several:?}");
    let reply = run(&mut b, "entity.spawnitem wood 1,20,2");
    assert!(reply[0].starts_with("spawned Item.woodx1.") && reply[0].ends_with(" at (1.00, 20.00, 2.00)"), "{reply:?}");
    let w = b.h.sim.world_mut();
    let dropped: Vec<&WorldItem> = w.query::<&WorldItem>().iter(w).collect();
    assert_eq!(dropped.len(), 1);
    assert!(reply[0].contains(&format!("x1.{} at", dropped[0].0.uid)), "{reply:?}");
}

#[test]
fn deleteentitybyid_kills_each_id_it_finds() {
    let (mut b, id, _) = boxed();
    assert_eq!(run(&mut b, &format!("debug.deleteentitybyid 999999999 {id}")), [format!("Deleting woodbox_deployed[{id}]\n")]);
    assert!(entity(&b, id).is_none());
}

#[test]
fn entid_answers_by_verb() {
    let (mut b, id, e) = boxed();
    let deployer = crate::entity::state_port::owner_id(b.h.sim.world(), e);
    assert_eq!(run(&mut b, &format!("entid maxhp {id} 500")), ["Set max health to 500"]);
    assert_eq!(crate::combat::max_health::max_health(b.h.sim.world(), e), 500.0);
    assert!(run(&mut b, &format!("entid repair {id}")).is_empty());
    assert_eq!(crate::combat::state::health(b.h.sim.world(), e), 500.0);
    assert_eq!(run(&mut b, &format!("entid maxhp {id} 0")), [format!("Removed max health override from woodbox_deployed[{id}]")]);
    assert_eq!(run(&mut b, &format!("entid who {id}")), [format!("Owner ID: {deployer}")]);
    assert_eq!(run(&mut b, &format!("entid auth {id}")), ["Entity has no auth list"]);
    assert_eq!(run(&mut b, &format!("entid dance {id}")), ["Unknown command"]);
    assert_eq!(run(&mut b, &format!("entid scale {id}")), ["Scale: (1.00, 1.00, 1.00)"]);
    assert_eq!(run(&mut b, &format!("entid scale {id} nope")), ["nope is not a valid scale"]);
    assert_eq!(run(&mut b, &format!("entid scale {id} 2")), ["Set scale to (2.00, 2.00, 2.00)"]);
    assert_eq!(run(&mut b, &format!("entid scale {id} default")), ["Reset scale"]);
    assert!(run(&mut b, &format!("entid lock {id}")).is_empty());
    assert!(flags::has(b.h.sim.world(), e, LOCKED));
    assert!(run(&mut b, &format!("entid unlock {id}")).is_empty());
    assert!(!flags::has(b.h.sim.world(), e, LOCKED));
}

#[test]
fn entid_auth_lists_a_cupboards_players() {
    let (mut b, f) = base(1.5, 0.0, 50);
    crate::conn::connection_mut(b.h.sim.world_mut(), ConnId(1)).unwrap().auth_level = 2;
    let (tc, _) = cupboard(&mut b, &f);
    let me = b.h.sim.world().get::<crate::entity::player::Player>(b.player()).unwrap();
    let (user, name) = (me.userid.to_string(), me.name.clone());
    let reply = run(&mut b, &format!("entid auth {tc}"));
    assert!(reply[0].starts_with("steamID") && reply[0].contains(&user) && reply[0].contains(&name), "{reply:?}");
}

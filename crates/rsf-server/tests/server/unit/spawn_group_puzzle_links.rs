use bevy_ecs::prelude::*;
use rsf_server::entity::{NetId, Networkable, Transform};
use rsf_server::math::Vec3;
use rsf_server::spawn_group::puzzle::PuzzleOf;
use rsf_server::spawn_group::puzzle_links::{GroupRef, carrier, groups, parse, with};
use rsf_server::truth::{PrefabInfo, Prefabs, StringPool};
use serde_json::json;

const GENERATOR: u32 = 1;
const OTHER: u32 = 2;

fn world() -> World {
    let mut w = World::new();
    let info = |id, class: &str| PrefabInfo { id, chain: vec![class.into()], ..Default::default() };
    w.insert_resource(Prefabs::new([info(GENERATOR, "ElectricGenerator"), info(OTHER, "BaseEntity")]));
    w.insert_resource(StringPool::new([("generator".to_owned(), GENERATOR), ("other".to_owned(), OTHER)].into()));
    w
}

fn put(w: &mut World, id: u64, prefab_id: u32, position: Vec3) -> Entity {
    let net = Networkable { id: NetId(id), prefab_id, group: None, creation_frame: 0 };
    w.spawn((net, Transform { position, ..Default::default() })).id()
}

#[test]
fn twin_generators_each_carry_their_own_reset() {
    let mut w = world();
    let at = Vec3::new(1.0, 2.0, 3.0);
    put(&mut w, 1, OTHER, at);
    let second = put(&mut w, 9, GENERATOR, at);
    let first = put(&mut w, 4, GENERATOR, at);
    let got = [(); 3].map(|()| {
        let (e, ..) = carrier(&mut w, at, Some("ElectricGenerator"))?;
        let sender = w.spawn_empty().id();
        w.entity_mut(e).insert(PuzzleOf(sender));
        Some(e)
    });
    assert_eq!(got, [Some(first), Some(second), None]);
}

#[test]
fn another_entity_on_the_point_does_not_hide_a_component() {
    let mut w = world();
    let at = Vec3::new(1.0, 2.0, 3.0);
    put(&mut w, 1, OTHER, at);
    assert_eq!(with::<PuzzleOf>(&mut w, at), None);
    let sender = w.spawn_empty().id();
    let wanted = put(&mut w, 2, OTHER, at);
    w.entity_mut(wanted).insert(PuzzleOf(sender));
    put(&mut w, 3, OTHER, at);
    assert_eq!(with::<PuzzleOf>(&mut w, at), Some(wanted));
}

fn live() -> Vec<GroupRef> {
    let group = |(place, handler): (&str, i64)| GroupRef { place: place.into(), handler: Some(handler) };
    [("b", 7), ("a", 9), ("c", 1), ("a", 8)].map(group).into()
}

#[test]
fn a_place_named_twice_is_two_groups() {
    let named = parse(&json!({ "$spawnGroups": ["a", "a", "b", "gone"] }));
    assert_eq!(groups(&live(), &named), [1, 3, 0]);
}

#[test]
fn groups_at_one_place_come_in_the_dumps_order() {
    let named = parse(&json!({ "$spawnGroups": ["a", "b", "a"], "$spawnGroupHandlers": [8, 7, 9] }));
    assert_eq!(groups(&live(), &named), [3, 0, 1]);
}

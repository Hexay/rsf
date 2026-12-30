//! A rented shop's closed front makes way for its open one, and comes back when the store closes.

use std::collections::HashMap;
use std::sync::Arc;

use bevy_ecs::prelude::*;
use rsf_physics::library::{ColliderLibrary, Part, PartShape, ToggledNode, ToggledParts};
use rsf_physics::{QueryFilter, layers::bit, v3};

use super::rentable_shop::{OPEN, SHOP, Street};
use crate::deployable::rentable::close::close_store;
use crate::entity::Transform;
use crate::physics::Physics;

const WALL: f32 = 0.0;
const SHUTTER: f32 = 3.0;
const COUNTER: f32 = 6.0;

/// Over the shop, clear of the players.
fn part(x: f32) -> Part {
    let shape = PartShape::Box { center: v3(x, 8.0, 0.0), size: v3(1.0, 1.0, 1.0) };
    Part { layer: 16, exclude_layers: 0, chain: Vec::new(), shape }
}

fn library() -> ColliderLibrary {
    let mut lib = ColliderLibrary::default();
    lib.insert_prefab(SHOP, vec![part(WALL), part(SHUTTER)]);
    let nodes = vec![
        ToggledNode { path: "ShopOpenRoot".into(), active: false, parts: vec![], asleep: vec![part(COUNTER)] },
        ToggledNode { path: "ShopClosedRoot".into(), active: true, parts: vec![1], asleep: vec![] },
    ];
    lib.adopt_toggled(ToggledParts { nodes: HashMap::from([(SHOP, nodes)]), meshes: Vec::new() });
    lib
}

/// Whether rays from above hit the wall, the shutter and the counter.
fn stands(s: &mut Street) -> [bool; 3] {
    let shop = s.shop;
    let w: &World = s.w();
    let at: rsf_physics::Vec3 = w.get::<Transform>(shop).unwrap().position.into();
    let filter = QueryFilter::mask(bit(16));
    [WALL, SHUTTER, COUNTER].map(|x| w.resource::<Physics>().world.raycast(at + v3(x, 12.0, 0.0), v3(0.0, -1.0, 0.0), 6.0, &filter).is_some())
}

#[test]
fn a_rented_shop_swaps_its_closed_front_for_the_open_one_until_it_closes() {
    let mut s = Street::with(300, |c| c.physics = Some(Physics { library: Arc::new(library()), ..Physics::empty() }));
    let shop = s.shop;
    assert_eq!(stands(&mut s), [true, true, false], "free");
    s.call(shop, OPEN);
    assert_eq!(stands(&mut s), [true, false, true], "rented");
    close_store(s.w(), shop, false);
    assert_eq!(stands(&mut s), [true, true, false], "closed again");
}

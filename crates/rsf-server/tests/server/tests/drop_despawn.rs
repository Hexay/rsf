//! `server.itemdespawn` and its siblings, set by an admin (`Item.GetDespawnDuration`,
//! `DroppedItemContainer.CalculateRemovalTime`).

use std::time::Duration;

use bevy_ecs::prelude::*;

use super::gather::CLOTH;
use super::pickup_rules::{BAG, SCRAP, with_items};
use super::pickup_timer::drop_visible;
use crate::combat::drop_container::removal_time;
use crate::conn::convars::ConsoleVars;
use crate::console::{Source, run};
use crate::entity::world_item::despawn_duration;
use crate::entity::{NetId, NetIndex};
use crate::gather::give::create;
use crate::math::Vec3;

const VARS: &str = r#"[
 {"fullName":"server.itemdespawn","current":"300","type":"Single","flags":["ServerAdmin"],"variable":true},
 {"fullName":"server.itemdespawn_quick","current":"30","type":"Single","flags":["ServerAdmin"],"variable":true},
 {"fullName":"server.itemdespawn_container_scale","current":"2","type":"Single","flags":["ServerAdmin"],"variable":true},
 {"fullName":"server.itemdespawn_container_max_multiplier","current":"24","type":"Int32","flags":["ServerAdmin"],"variable":true}]"#;

fn set(w: &mut World, lines: &[&str]) {
    w.insert_resource(ConsoleVars::from_json(VARS).unwrap());
    for line in lines {
        run(w, &Source::Server, line);
    }
}

/// det-gather-backpack f1630.
#[test]
fn a_dropped_item_goes_after_the_admins_itemdespawn() {
    let mut p = with_items();
    let at = Vec3::new(p.pos.x + 1.0, p.pos.y + 1.0, p.pos.z);
    let w = p.h.sim.world_mut();
    set(w, &["server.itemdespawn 8"]);
    let item = create(w, SCRAP, 3).unwrap();
    let after = despawn_duration(w, &item);
    let id = drop_visible(w, item, at);
    let there = |w: &World| w.resource::<NetIndex>().0.contains_key(&NetId(id));
    p.h.advance(Duration::from_secs_f32(after - 1.0));
    assert!(there(p.h.sim.world()), "{after} s");
    p.h.advance(Duration::from_secs(2));
    assert!(after < 300.0 && !there(p.h.sim.world()), "{after} s");
}

#[test]
fn a_filled_backpack_is_capped_by_the_max_multiplier() {
    let mut p = with_items();
    let w = p.h.sim.world_mut();
    let mut bag = create(w, BAG, 1).unwrap();
    for _ in 0..5 {
        let cloth = create(w, CLOTH, 1).unwrap();
        bag.contents.as_mut().unwrap().insert(cloth).unwrap();
    }
    set(w, &["server.itemdespawn 10"]);
    let whole = despawn_duration(w, &bag);
    set(w, &["server.itemdespawn 10", "server.itemdespawn_container_max_multiplier 2"]);
    assert_eq!((whole >= 50.0, despawn_duration(w, &bag)), (true, 20.0), "{whole}");
}

#[test]
fn a_container_that_isnt_item_based_scales_itemdespawn() {
    let mut p = with_items();
    let w = p.h.sim.world_mut();
    let e = w.spawn_empty().id();
    assert_eq!(removal_time(w, e), 9600.0);
    set(w, &["server.itemdespawn 10", "server.itemdespawn_container_scale 3"]);
    assert_eq!(removal_time(w, e), 480.0);
}

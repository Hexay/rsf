//! The invokes a new `DroppedItem` queues: `InitializeItem`'s before `Spawn`, then `ServerInit`'s.

use bevy_ecs::prelude::*;

use super::pickup_rules::{BAG, with_items};
use crate::entity::global::SEND_GLOBAL_NETWORK_UPDATE;
use crate::entity::invoke_handler::{InvokeHandler, Key, apply_adds_now};
use crate::entity::invoke_lockstep::{IDLE_DESTROY, SEND_ITEM_UPDATE};
use crate::entity::world_item::{GENERIC_WORLD_PREFAB, drop};
use crate::gather::give::create;
use crate::item::Item;
use crate::math::Vec3;
use crate::npc::poses::NPT;
use crate::truth::Prefabs;
use crate::weapons::world_object::create_world_object;

fn queued(make: fn(&mut World, Item, Vec3) -> Option<Entity>) -> Vec<&'static str> {
    let mut p = with_items();
    let at = Vec3::new(p.pos.x + 1.0, p.pos.y + 1.0, p.pos.z);
    let w = p.h.sim.world_mut();
    let prefab = w.resource::<Prefabs>().id_of(GENERIC_WORLD_PREFAB).unwrap();
    w.resource_mut::<Prefabs>().get_mut(prefab).unwrap().position_tick = Some((0.1, false));
    w.insert_resource(InvokeHandler::default());
    let item = create(w, BAG, 1).unwrap();
    let e = make(w, item, at).unwrap();
    apply_adds_now(w);
    w.resource::<InvokeHandler>().listed_all().filter(|(a, _)| a.key == Key::named(e, a.key.method)).map(|(a, _)| a.key.method).collect()
}

/// det-gather-backpack f811: `UpdateItem` leaves before the first `EntityPosition`, whose repeat draws its jitter.
#[test]
fn a_new_world_item_queues_its_update_then_its_position_tick() {
    let want = [SEND_ITEM_UPDATE, NPT, IDLE_DESTROY, SEND_GLOBAL_NETWORK_UPDATE];
    assert_eq!(queued(drop), want);
    assert_eq!(queued(|w, item, at| create_world_object(w, item, at.into(), rsf_physics::Vec3::ZERO, None)), want);
}

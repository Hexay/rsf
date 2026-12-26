//! The invokes a new `DroppedItem` queues: `InitializeItem`'s before `Spawn`, then `ServerInit`'s.

use bevy_ecs::prelude::*;

use super::pickup_rules::{BAG, with_items};
use crate::entity::global::SEND_GLOBAL_NETWORK_UPDATE;
use crate::entity::invoke_handler::{InvokeHandler, Key, apply_adds_now};
use crate::entity::invoke_lockstep::{IDLE_DESTROY, SEND_ITEM_UPDATE};
use crate::entity::world_item::{GENERIC_WORLD_PREFAB, drop};
use crate::gather::give::create;
use crate::config::ServerConfig;
use crate::item::Item;
use crate::item_physics::buoyant::CHECK_SLEEP;
use crate::math::Vec3;
use crate::npc::poses::NPT;
use crate::truth::{Prefabs, StringPool};
use crate::weapons::world_object::create_world_object;

fn queued(make: fn(&mut World, Item, Vec3) -> Option<Entity>) -> Vec<&'static str> {
    queued_with(make, |_| {})
}

fn queued_with(make: fn(&mut World, Item, Vec3) -> Option<Entity>, setup: impl FnOnce(&mut World)) -> Vec<&'static str> {
    let mut p = with_items();
    let at = Vec3::new(p.pos.x + 1.0, p.pos.y + 1.0, p.pos.z);
    let w = p.h.sim.world_mut();
    setup(w);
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

/// A truth dir whose buoyancy.json gives the backpack's world model a Buoyancy on its root, as the real one has.
fn buoyant_backpack(w: &mut World) {
    let model = crate::item_physics::world_model::item_model(w, BAG, 1);
    let path = w.resource::<StringPool>().name(model).to_owned();
    let dir = std::env::temp_dir().join(format!("rsf-buoyant-backpack-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let json = serde_json::json!({"prefabs": {path: {"buoyancy": [{"$path": "", "$nodes": []}]}}});
    std::fs::write(dir.join("buoyancy.json"), json.to_string()).unwrap();
    w.resource_mut::<ServerConfig>().truth = dir;
}

/// det-gather-backpack f873: the draw of the backpack's first sleep check, 0.5 s after its drop at f857.
#[test]
fn a_buoyant_world_model_queues_its_sleep_check_after_server_init() {
    let want = [SEND_ITEM_UPDATE, NPT, IDLE_DESTROY, CHECK_SLEEP, SEND_GLOBAL_NETWORK_UPDATE];
    assert_eq!(queued_with(drop, buoyant_backpack), want);
}

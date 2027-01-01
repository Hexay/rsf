//! `NpcFoodManager`'s server call points (BaseCorpse ServerInit / TransformChanged /
//! DestroyShared, WorldItem InitializeItem / DoServerDestroy's DestroyItem,
//! DroppedItem.TransformChanged). The manager lives with the others (hazards.rs).

use bevy_ecs::prelude::*;

use super::hazards::{self, WorldHazards};
use crate::combat::corpse_port::{self, FoodManagerCall};
use crate::entity::Networkable;
use crate::truth::Prefabs;

fn apply(world: &mut World, call: FoodManagerCall) {
    let (FoodManagerCall::Add(e) | FoodManagerCall::Move(e) | FoodManagerCall::Remove(e)) = call;
    let Some(n) = world.get::<Networkable>(e).map(|n| (n.id.0, n.prefab_id)) else { return };
    hazards::with(world, |m, w| {
        let env = &mut WorldHazards(w);
        match call {
            FoodManagerCall::Add(_) => {
                let path = w.resource::<Prefabs>().get(n.1).map(|p| p.path.as_str()).unwrap_or_default();
                let short = std::path::Path::new(path).file_stem().and_then(|s| s.to_str()).unwrap_or_default();
                m.food.add(env, n.0, &format!("{short}_{}", n.0));
            }
            FoodManagerCall::Move(_) => m.food.move_entity(env, n.0),
            FoodManagerCall::Remove(_) => {
                m.food.remove(env, n.0);
            }
        }
    });
}

/// BaseCorpse.ServerInit's and WorldItem.InitializeItem's `NpcFoodManager.Add(this)`: `Add`
/// keeps only food (a corpse, a DroppedItem of meat), so every initialised entity is offered.
pub fn server_init(world: &mut World, e: Entity) {
    apply(world, FoodManagerCall::Add(e));
}

/// BaseCorpse/DroppedItem.TransformChanged's `NpcFoodManager.Move(this)`, after the base's.
pub fn transform_changed(world: &mut World, e: Entity) {
    apply(world, corpse_port::transform_changed(e));
}

/// `NpcFoodManager.Remove(e)`'s answer: whether it was there.
pub(super) fn remove(world: &mut World, e: Entity) -> bool {
    let Some(id) = world.get::<Networkable>(e).map(|n| n.id.0) else { return false };
    let mut removed = false;
    hazards::with(world, |m, w| removed = m.food.remove(&mut WorldHazards(w), id));
    removed
}

/// BaseCorpse.DestroyShared's and WorldItem.DoServerDestroy → DestroyItem's
/// `NpcFoodManager.Remove(this)`. A held item's other exits (pickup's RemoveItem, a merge's
/// DestroyItem, Item.RemoveFromWorld) all kill it in the same call, so its kill stands for them.
pub fn destroy_shared(world: &mut World, e: Entity) {
    if let Some(c) = corpse_port::destroy_shared(e, true) {
        apply(world, c);
    }
}

/// At `Ai`'s insert: the food already initialised, in net id order (a restore's Spawn + Load
/// order: `lifecycle::init_restored`).
pub(super) fn seed(world: &mut World) {
    let mut es: Vec<(u64, Entity)> = world.query::<(Entity, &Networkable)>().iter(world).map(|(e, n)| (n.id.0, e)).collect();
    es.sort_unstable();
    for (_, e) in es {
        server_init(world, e);
    }
}

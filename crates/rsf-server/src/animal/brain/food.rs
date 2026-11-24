//! `NpcFoodManager` on the server: rsf-ai `hazards::FoodManager` on [`Ai`], fed at vanilla's call
//! points (BaseCorpse ServerInit / TransformChanged / DestroyShared, WorldItem InitializeItem /
//! DoServerDestroy's DestroyItem, DroppedItem.TransformChanged).
//! Gotcha: a brain pass holds `Ai` out of the world while its writes land (ragdolls make corpses,
//! bites kill), so the pass lends the grid to `Pass` ([`lend`]) and every hook reaches it there.

use bevy_ecs::prelude::*;
use rsf_ai::hazards::{FoodManager, HazardEnv};

use super::{Ai, Pass};
use crate::combat::corpse_port::{self, FoodManagerCall};
use crate::entity::world_item::WorldItem;
use crate::entity::{NetId, NetIndex, Networkable, Transform};
use crate::truth::{ItemDefinitions, Prefabs};

/// What the food grid reads of an entity (fire members: TODO(exact) NpcFireManager is unhosted).
pub(super) struct WorldHazards<'w>(pub &'w World);

impl WorldHazards<'_> {
    fn entity(&self, id: u64) -> Option<Entity> {
        self.0.resource::<NetIndex>().0.get(&NetId(id)).copied()
    }

    fn is_type(&self, id: u64, class: &str) -> bool {
        let w = self.0;
        self.entity(id).and_then(|e| w.get::<Networkable>(e)).and_then(|n| w.resource::<Prefabs>().get(n.prefab_id)).is_some_and(|p| p.is(class))
    }
}

impl HazardEnv for WorldHazards<'_> {
    fn now(&self) -> f64 {
        crate::clocks::vanilla::time(self.0)
    }

    fn draw_range(&mut self, site: &'static str, _: f32, _: f32) -> f32 {
        unreachable!("{site}: NpcFoodManager draws nothing")
    }

    fn is_valid(&mut self, id: u64) -> bool {
        self.entity(id).is_some()
    }

    fn position(&mut self, id: u64) -> rsf_ai::math::V3 {
        let p = self.entity(id).and_then(|e| self.0.get::<Transform>(e)).map_or(crate::math::Vec3::ZERO, |t| t.position);
        [p.x, p.y, p.z]
    }

    fn has_on_fire_flag(&mut self, _: u64) -> bool {
        false
    }

    fn is_open_flame_oven_on(&mut self, _: u64) -> bool {
        false
    }

    fn log_issues(&self) -> bool {
        false
    }

    fn log_warning(&mut self, msg: String) {
        tracing::warn!("{msg}");
    }

    fn dropped_item_is_meat(&mut self, id: u64) -> Option<bool> {
        if !self.is_type(id, "DroppedItem") {
            return None;
        }
        let w = self.0;
        let item = self.entity(id).and_then(|e| w.get::<WorldItem>(e));
        Some(item.and_then(|i| w.resource::<ItemDefinitions>().get(i.0.itemid)).is_some_and(|d| d.meat))
    }

    fn is_corpse(&mut self, id: u64) -> bool {
        self.is_type(id, "BaseCorpse")
    }
}

/// `f` on the food grid where it is now: the pass's loan (an inline call puts a lent-out `Ai`
/// back: predator_inline.rs), else `Ai`'s; nothing without `Ai`.
fn with_grid(world: &mut World, f: impl FnOnce(&mut FoodManager, &mut WorldHazards)) {
    if world.get_resource::<Pass>().is_some_and(|p| p.food.is_some()) {
        world.resource_scope::<Pass, _>(|w, mut p| {
            if let Some(g) = &mut p.food {
                f(g, &mut WorldHazards(w));
            }
        });
    } else if world.contains_resource::<Ai>() {
        world.resource_scope::<Ai, _>(|w, mut ai| f(&mut ai.food, &mut WorldHazards(w)));
    }
}

/// `f` on the food grid as [`with_grid`] finds it, read-only.
pub(super) fn with_grid_read<R>(world: &World, f: impl FnOnce(&FoodManager) -> R) -> Option<R> {
    match world.get_resource::<Pass>().and_then(|p| p.food.as_ref()) {
        Some(g) => Some(f(g)),
        None => world.get_resource::<Ai>().map(|ai| f(&ai.food)),
    }
}

/// While a pass holds `ai` out of the world, its grid waits on `Pass` for the hooks. False: an
/// outer scope's loan stands (`ai` was put back empty).
#[must_use]
pub(super) fn lend(world: &mut World, ai: &mut Ai) -> bool {
    if world.get_resource::<Pass>().is_some_and(|p| p.food.is_some()) {
        return false;
    }
    let g = std::mem::take(&mut ai.food);
    match world.get_resource_mut::<Pass>() {
        Some(mut p) => p.food = Some(g),
        None => world.insert_resource(Pass { at: f64::NEG_INFINITY, food: Some(g) }),
    }
    true
}

/// The grid `lend` lent (when it did), back on `ai`.
pub(super) fn take_back(world: &mut World, ai: &mut Ai, lent: bool) {
    if lent && let Some(g) = world.get_resource_mut::<Pass>().and_then(|mut p| p.food.take()) {
        ai.food = g;
    }
}

fn apply(world: &mut World, call: FoodManagerCall) {
    let (FoodManagerCall::Add(e) | FoodManagerCall::Move(e) | FoodManagerCall::Remove(e)) = call;
    let Some(n) = world.get::<Networkable>(e).map(|n| (n.id.0, n.prefab_id)) else { return };
    with_grid(world, |g, env| match call {
        FoodManagerCall::Add(_) => {
            let w: &World = env.0;
            let path = w.resource::<Prefabs>().get(n.1).map(|p| p.path.as_str()).unwrap_or_default();
            let short = std::path::Path::new(path).file_stem().and_then(|s| s.to_str()).unwrap_or_default();
            g.add(env, n.0, &format!("{short}_{}", n.0));
        }
        FoodManagerCall::Move(_) => g.move_entity(env, n.0),
        FoodManagerCall::Remove(_) => {
            g.remove(env, n.0);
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

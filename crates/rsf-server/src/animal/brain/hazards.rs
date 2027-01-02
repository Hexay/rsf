//! The Gen2 NPC managers on the server: rsf-ai's `NpcFoodManager` / `NpcFireManager` /
//! `NpcNoiseManager` on [`Ai`], fed at vanilla's call points (food.rs, fire.rs, noise.rs) and ticked at
//! ServerMgr.Update's "NpcManagers.Tick" ([`tick`]).
//! Gotcha: a brain pass holds `Ai` out of the world while its writes land (ragdolls make corpses,
//! bites kill), so the pass lends the managers to `Pass` ([`lend`]) and every hook reaches them there.

use bevy_ecs::prelude::*;
use rsf_ai::hazards::{FireManager, FoodManager, HazardEnv};
use rsf_ai::noise::{NoiseEnv, NoiseManager};

use super::{Ai, Pass};
use crate::base::flags::{self, ON, ON_FIRE};
use crate::entity::world_item::WorldItem;
use crate::entity::net_cached::with_query;
use crate::entity::{NetId, NetIndex, Networkable, Transform};
use crate::events::smoke_grenade::is_smoke_grenade;
use crate::truth::{ItemDefinitions, Prefabs};
use crate::weapons::explosive::{Explosive, has_flag};

#[derive(Default)]
pub struct Managers {
    pub food: FoodManager,
    pub fire: FireManager,
    pub noise: NoiseManager,
    /// `SmokeGrenadeManager`'s lit smoke grenades, where they are at the frame's start: one lights and goes out in
    /// LateUpdate and moves in FixedUpdate.
    pub smoke: Vec<rsf_ai::math::V3>,
}

fn lit_smoke(world: &mut World) -> Vec<rsf_ai::math::V3> {
    let lit = with_query::<(Entity, &Transform), With<Explosive>, _>(world, |q, w| {
        q.iter(w).filter(|&(e, _)| has_flag(w, e, ON)).map(|(e, t)| (e, [t.position.x, t.position.y, t.position.z])).collect::<Vec<_>>()
    });
    lit.into_iter().filter(|&(e, _)| is_smoke_grenade(world, e)).map(|(_, p)| p).collect()
}

/// What the managers read of an entity.
pub(super) struct WorldHazards<'w>(pub &'w World);

impl WorldHazards<'_> {
    pub(super) fn entity(&self, id: u64) -> Option<Entity> {
        self.0.resource::<NetIndex>().0.get(&NetId(id)).copied()
    }

    fn prefab(&self, id: u64) -> Option<&crate::truth::PrefabInfo> {
        let w = self.0;
        self.entity(id).and_then(|e| w.get::<Networkable>(e)).and_then(|n| w.resource::<Prefabs>().get(n.prefab_id))
    }

    fn is_type(&self, id: u64, class: &str) -> bool {
        self.prefab(id).is_some_and(|p| p.is(class))
    }

    fn has_flag(&self, id: u64, flag: i32) -> bool {
        self.entity(id).is_some_and(|e| flags::has(self.0, e, flag))
    }
}

impl HazardEnv for WorldHazards<'_> {
    fn now(&self) -> f64 {
        crate::clocks::vanilla::time(self.0)
    }

    fn draw_range(&mut self, site: &'static str, _: f32, _: f32) -> f32 {
        unreachable!("{site}: only a manager's Tick draws (`Ticking`)")
    }

    fn is_valid(&mut self, id: u64) -> bool {
        self.entity(id).is_some()
    }

    fn position(&mut self, id: u64) -> rsf_ai::math::V3 {
        let p = self.entity(id).and_then(|e| self.0.get::<Transform>(e)).map_or(crate::math::Vec3::ZERO, |t| t.position);
        [p.x, p.y, p.z]
    }

    fn has_on_fire_flag(&mut self, id: u64) -> bool {
        self.has_flag(id, ON_FIRE)
    }

    fn is_open_flame_oven_on(&mut self, id: u64) -> bool {
        let open = self.prefab(id).is_some_and(|p| p.is("BaseOven") && p.fields.base.oven.as_ref().is_some_and(|o| o.has_open_flame));
        open && self.has_flag(id, ON)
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

impl NoiseEnv for WorldHazards<'_> {
    fn now(&self) -> f64 {
        HazardEnv::now(self)
    }

    fn draw_range(&mut self, site: &'static str, min: f32, max: f32) -> f32 {
        HazardEnv::draw_range(self, site, min, max)
    }

    fn is_valid(&mut self, id: u64) -> bool {
        HazardEnv::is_valid(self, id)
    }

    fn position(&mut self, id: u64) -> rsf_ai::math::V3 {
        HazardEnv::position(self, id)
    }
}

/// A manager's `Tick`: `Random.Range` through `crate::rand` (census keys "NpcFireManager.Tick",
/// "NpcNoiseManager.Tick").
struct Ticking<'w>(&'w mut World);

impl Ticking<'_> {
    fn read(&self) -> WorldHazards<'_> {
        WorldHazards(self.0)
    }
}

impl HazardEnv for Ticking<'_> {
    fn now(&self) -> f64 {
        HazardEnv::now(&self.read())
    }

    fn draw_range(&mut self, site: &'static str, min: f32, max: f32) -> f32 {
        crate::rand::range(self.0, site, min, max)
    }

    fn is_valid(&mut self, id: u64) -> bool {
        HazardEnv::is_valid(&mut self.read(), id)
    }

    fn position(&mut self, id: u64) -> rsf_ai::math::V3 {
        HazardEnv::position(&mut self.read(), id)
    }

    fn has_on_fire_flag(&mut self, id: u64) -> bool {
        self.read().has_on_fire_flag(id)
    }

    fn is_open_flame_oven_on(&mut self, id: u64) -> bool {
        self.read().is_open_flame_oven_on(id)
    }

    fn log_issues(&self) -> bool {
        self.read().log_issues()
    }

    fn log_warning(&mut self, msg: String) {
        self.read().log_warning(msg);
    }

    fn dropped_item_is_meat(&mut self, id: u64) -> Option<bool> {
        self.read().dropped_item_is_meat(id)
    }

    fn is_corpse(&mut self, id: u64) -> bool {
        self.read().is_corpse(id)
    }
}

impl NoiseEnv for Ticking<'_> {
    fn now(&self) -> f64 {
        HazardEnv::now(self)
    }

    fn draw_range(&mut self, site: &'static str, min: f32, max: f32) -> f32 {
        HazardEnv::draw_range(self, site, min, max)
    }

    fn is_valid(&mut self, id: u64) -> bool {
        HazardEnv::is_valid(self, id)
    }

    fn position(&mut self, id: u64) -> rsf_ai::math::V3 {
        HazardEnv::position(self, id)
    }
}

/// `f` on the managers where they are now: the pass's loan (an inline call puts a lent-out `Ai`
/// back: predator_inline.rs), else `Ai`'s; nothing without `Ai`.
pub(super) fn with(world: &mut World, f: impl FnOnce(&mut Managers, &mut World)) {
    if world.get_resource::<Pass>().is_some_and(|p| p.hazards.is_some()) {
        world.resource_scope::<Pass, _>(|w, mut p| {
            if let Some(m) = &mut p.hazards {
                f(m, w);
            }
        });
    } else if world.contains_resource::<Ai>() {
        world.resource_scope::<Ai, _>(|w, mut ai| f(&mut ai.hazards, w));
    }
}

/// `f` on the managers as [`with`] finds them, read-only.
pub(super) fn with_read<R>(world: &World, f: impl FnOnce(&Managers) -> R) -> Option<R> {
    match world.get_resource::<Pass>().and_then(|p| p.hazards.as_ref()) {
        Some(m) => Some(f(m)),
        None => world.get_resource::<Ai>().map(|ai| f(&ai.hazards)),
    }
}

/// While a pass holds `ai` out of the world, its managers wait on `Pass` for the hooks. False: an
/// outer scope's loan stands (`ai` was put back empty).
#[must_use]
pub(super) fn lend(world: &mut World, ai: &mut Ai) -> bool {
    if world.get_resource::<Pass>().is_some_and(|p| p.hazards.is_some()) {
        return false;
    }
    let m = std::mem::take(&mut ai.hazards);
    super::pass_mut(world).hazards = Some(m);
    true
}

/// The managers `lend` lent (when it did), back on `ai`.
pub(super) fn take_back(world: &mut World, ai: &mut Ai, lent: bool) {
    if lent && let Some(m) = world.get_resource_mut::<Pass>().and_then(|mut p| p.hazards.take()) {
        ai.hazards = m;
    }
}

/// ServerMgr.Update's "NpcManagers.Tick" — NpcFireManager.Tick, NpcNoiseManager.Tick,
/// right before the FSM work queue. TODO(exact): NpcCoverManager.Tick (no cover manager hosted).
pub(super) fn tick(world: &mut World) {
    with(world, |m, w| {
        m.fire.tick(&mut Ticking(w));
        m.noise.tick(&mut Ticking(w));
        m.smoke = lit_smoke(w);
    });
}

/// [`tick`] on a det boot, before the start frame's reseed: vanilla's last pre-start
/// ServerMgr.Update ticks the managers at `Time.time` 0 (det-ai-short rand.jsonl), its draws boot draws.
pub fn boot_tick(world: &mut World) {
    tick(world);
}

/// NpcNoiseManager's `InvokeRepeating(RemoveOldNoises, 0, 0)` (AddNoise starts it, nothing
/// stops it): each frame's InvokeHandler.LateUpdate. Only TickHearing reads the noises, so after
/// the FSM queue stands for it.
pub(super) fn late(world: &mut World) {
    with(world, |m, w| m.noise.remove_old_noises(crate::clocks::vanilla::time(w)));
}

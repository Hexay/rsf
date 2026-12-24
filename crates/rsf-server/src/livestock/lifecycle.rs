//! `LivestockAnimal`'s population and living-special statics over an animal's life: a loaded
//! animal's `ServerInit` JoinPopulation and `AutoLoadSyncVars` RememberSpecial (a fresh spawn's
//! join runs in `init::server_init`), and `DoServerDestroy`'s LeavePopulation and ForgetSpecial.

use bevy_ecs::prelude::*;
use rsf_ai::animal::syncvars::SyncRead;
use rsf_ai::livestock::{Acquaintance, AgeStage, Livestock};
use rsf_ai::livestock::specials::Specials;
use rsf_ai::livestock::syncvars::LivestockSyncEnv;
use rsf_ai::math::V3;
use rsf_net::NetReader;

use super::world_env::{Outputs, WorldEnv};
use crate::entity::Networkable;
use crate::truth::Prefabs;

impl LivestockSyncEnv for WorldEnv<'_> {
    fn is_server(&self) -> bool {
        true
    }
}

/// `NetRead` over the auto-saved `syncVars`: a read past the end throws (`BufferStream`).
struct Reader<'a>(NetReader<'a>);

impl SyncRead for Reader<'_> {
    fn bool(&mut self) -> Option<bool> {
        self.0.bool().ok()
    }
    fn int32(&mut self) -> Option<i32> {
        self.0.i32().ok()
    }
    fn string(&mut self) -> Option<String> {
        self.0.game_string(256).ok()
    }
    fn entity_id(&mut self) -> Option<u64> {
        self.0.u64().ok()
    }
    fn vector3(&mut self) -> Option<V3> {
        self.0.vector3().ok().map(|v| [v.x, v.y, v.z])
    }
}

pub(super) fn is_livestock(world: &World, e: Entity) -> bool {
    world.get::<Networkable>(e).and_then(|n| world.get_resource::<Prefabs>()?.get(n.prefab_id)).is_some_and(|i| i.fields.livestock.is_some())
}

/// `e`'s species and its auto-saved vars read into a fresh `Livestock` (`AutoLoadSyncVars`) against
/// `specials`; `None` when `e` is no livestock.
pub(super) fn loaded(world: &mut World, e: Entity, specials: &mut Specials) -> Option<Livestock> {
    let info = world.get::<Networkable>(e).and_then(|n| world.get_resource::<Prefabs>()?.get(n.prefab_id))?;
    let f = info.fields.livestock.clone()?;
    let age = if f.infant { AgeStage::Infant } else { AgeStage::Adult };
    let mut l = Livestock { params: f.params, species: f.species, age, ..Default::default() };
    let bytes = crate::entity::sync_vars::bytes(world, e).map(<[u8]>::to_vec);
    let mut env = WorldEnv { world, e, night: false, writes: false, pre_spawn: false, out: Outputs::default() };
    let mut r = bytes.as_deref().map(|b| Reader(NetReader::new(b)));
    l.auto_load(&mut env, specials, r.as_mut().map(|r| r as &mut dyn SyncRead));
    Some(l)
}

/// `e` as a timer's `Fire` reads it: [`loaded`], then the needs, acquaintances,
/// `conditionUnsentHealth` and `DecayStarted` as they stand now.
pub(super) fn live(world: &mut World, e: Entity) -> Option<Livestock> {
    let mut l = loaded(world, e, &mut Specials::default())?;
    l.needs = crate::clocks::needs(world, e).iter().map(|n| n.0).collect();
    let known = super::familiarity::acquaintances(world, e);
    l.acquaintances = Some(known.iter().map(|a| Acquaintance { user_id: a.user_id, seconds: a.seconds }).collect());
    l.life.condition_unsent_health = super::condition::unsent_health(world, e);
    l.decay_started = super::age::decay_started(world, e);
    Some(l)
}

/// port: Rust.Ai.Gen2.LivestockAnimal.ServerInit — a live snapshot's animal's `JoinPopulation`
/// and `NeedsQueue.Add` (`join`; a disk boot's ran in `init::server_init`); its
/// `AutoLoadSyncVars` → `OnSyncVar_AnimalName(null, name)` → `RememberSpecial(name, false)`.
#[crate::probe::hit]
pub fn on_load(world: &mut World, e: Entity, join: bool) {
    if !is_livestock(world, e) {
        return;
    }
    let now = crate::determinism::start::load_time(world);
    let joined = super::statics::with(world, |world, s| {
        if join {
            s.needs_queue.add(e, now);
        }
        if let Some(l) = loaded(world, e, &mut s.specials)
            && join
        {
            l.join_population(&mut s.population);
        }
    });
    if joined.is_none() {
        tracing::debug!(target: "rsf_server::validate", "livestock {e:?}: loaded before PopulationTick, joined no population");
    }
}

/// port: Rust.Ai.Gen2.LivestockAnimal.DoServerDestroy — after `base.DoServerDestroy()`: NeedsQueue.Remove, LeavePopulation, ForgetSpecial
// TODO(exact): IsLeading → ReleaseLeaderSpeed stays with lead.rs
#[crate::probe::hit]
pub fn on_destroy(world: &mut World, e: Entity) {
    if !is_livestock(world, e) {
        return;
    }
    super::statics::with(world, |world, s| {
        s.needs_queue.remove(e);
        // the name alone: a throwaway set keeps the read's RememberSpecial off the living table
        let Some(l) = loaded(world, e, &mut Specials::default()) else { return };
        l.leave_population(&mut s.population);
        let env = WorldEnv { world, e, night: false, writes: false, pre_spawn: false, out: Outputs::default() };
        l.forget_special(&env, &mut s.specials, l.animal_name.as_deref());
    });
}

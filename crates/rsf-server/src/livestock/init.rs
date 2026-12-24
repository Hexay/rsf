//! `LivestockAnimal.ServerInit` and its subclasses' on a fresh spawn, before `Spawn`'s first send,
//! and on a disk boot's loaded animal, its `Load` after (the saved state wins, as `entity::init_flags`).

use bevy_ecs::prelude::*;
use rsf_ai::livestock::life::Statics;
use rsf_ai::livestock::produce::Fleece;
use rsf_ai::livestock::{AgeStage, Livestock};

use super::world_env::{Outputs, WorldEnv};
use crate::base::flags;
use crate::entity::Networkable;
use crate::entity::saved::Restored;
use crate::truth::Prefabs;

/// `Cow.MilkReady` / `Sheep.ShearReady`.
const RESERVED9: i32 = flags::RESERVED9;

/// rsf-ai's `InitShared` + `ServerInit` over the World: draws at their sites (`rand`;
/// research/ai/livestock.md § Open lists them in vanilla's order); the syncVars they set are the
/// first snapshot's, the ones they queued go out on the queue's flush (`entity::sync_vars::queue`).
/// port: Sheep.ServerInit — `SyncShearReady`: ShearReady = `ShornQuadrants != 15`; a fresh sheep's are 0.
/// port: Cow.ServerInit — `SetMilkReady(IsFemale)`.
/// The record and timers: `record::write`, `start_timers`.
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    let loading = world.contains_resource::<crate::stability::LoadingSave>();
    if loading && !super::disk_boot(world) {
        return;
    }
    let Some(info) = world.get::<Networkable>(e).and_then(|n| world.get_resource::<Prefabs>()?.get(n.prefab_id)) else { return };
    let Some(f) = info.fields.livestock.clone() else { return };
    let (sheep, cow) = (info.is("Sheep"), info.is("Cow"));
    let cv = super::convars::of(world);
    let night = crate::metabolism::sun::is_night(world);
    let uid = world.get::<Networkable>(e).map(|n| n.id.0);
    // the recording tags ServerInit's own draws (IsMale, the special, timers, sleep, familiarity) with the animal
    let now = if loading { crate::determinism::start::load_time(world) } else { crate::determinism::start::time(world) };
    let init = |world: &mut World| {
        super::statics::with(world, |world, s| {
            s.needs_queue.add(e, now);
            let languages = s.languages(world);
            let mut l = Livestock { params: f.params, species: f.species, age: if f.infant { AgeStage::Infant } else { AgeStage::Adult }, ..Default::default() };
            l.init_shared();
            let out = Outputs { languages, ..Default::default() };
            let mut env = WorldEnv { world, e, night, writes: false, pre_spawn: true, out };
            l.server_init(&mut env, Statics { population: &mut s.population, names: &mut s.names, specials: &mut s.specials }, &cv);
            (l, env.out)
        })
    };
    let Some((l, out)) = crate::rand::with_scope(world, uid, init) else {
        tracing::debug!(target: "rsf_server::validate", "livestock {e:?}: no PopulationTick, ServerInit skipped");
        return;
    };
    let timers = out.timers.clone();
    if loading {
        // Load(fromDisk) then restores the saved syncVars, record and flags over ServerInit's
        start_timers(world, e, &timers);
        if let Some(disk) = world.get::<crate::persist::load::SavedRecord>(e).map(|r| r.0.clone()) {
            super::load_record(world, e, &disk, true);
        }
        // the load restores the values, not the queue: ServerInit's QueueSyncVars still send
        for id in out.queued {
            crate::entity::sync_vars::queue(world, e, id, super::sync::layout);
        }
        return;
    }
    write_sync_vars(world, e, &l, sheep, out);
    super::record::write(world, e, &l);
    start_timers(world, e, &timers);
    let ready = if sheep {
        true
    } else if cow {
        !l.is_male
    } else {
        return;
    };
    // the scope's SendNetworkUpdate returns before Spawn's send (`!isSpawned`): a local write
    flags::set_local(world, e, RESERVED9, ready);
}

/// The `PersistentTimer.Start`s `ServerInit` made (InitAging, InitDung), from this step's `Time.time`.
// TODO(exact): Sheep.ServerInit's shear timer (6) and the pregnancy/breed timers have no invoke yet
pub(super) fn start_timers(world: &mut World, e: Entity, timers: &[(i32, f32)]) {
    let now = world.resource::<crate::sim::SimTime>().seconds();
    for &(id, secs) in timers {
        match id {
            super::age::AGE_TIMER => super::age::start(world, e, now, secs),
            super::dung::DUNG_TIMER => super::dung::start(world, e, now, secs),
            _ => tracing::debug!(target: "rsf_server::validate", "livestock {e:?}: ServerInit timer {id} not run"),
        }
    }
}

/// `AutoSaveSyncVars`' bytes onto the record the snapshot carries, then `QueueSyncVar` of each var
/// `ServerInit`'s setters changed.
pub(super) fn write_sync_vars(world: &mut World, e: Entity, l: &Livestock, sheep: bool, out: Outputs) {
    let mut bytes = Vec::new();
    let mut env = WorldEnv { world, e, night: false, writes: false, pre_spawn: true, out: Outputs::default() };
    if sheep {
        Fleece::default().write_autosave(l, &mut env, &mut bytes);
    } else {
        l.write_autosave(&mut env, &mut bytes);
    }
    let Some(mut r) = world.get_mut::<Restored>(e) else { return };
    r.0.base_entity.get_or_insert_with(Default::default).sync_vars = Some(bytes);
    for id in out.queued {
        crate::entity::sync_vars::queue(world, e, id, super::sync::layout);
    }
}

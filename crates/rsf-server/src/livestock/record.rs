//! A fresh spawn's `livestockAnimal` disk record: rsf-ai's `Livestock::save` (port
//! LivestockAnimal.Save) of the animal `ServerInit` built. Each save then moves it on as it does a
//! loaded record's: needs (`clocks::save`), acquaintances (`familiarity::save`), timers
//! (`persist::clocks`, `timers::Persistent`).

use bevy_ecs::prelude::*;
use rsf_ai::livestock::persist::{PersistEnv, Saved};
use rsf_ai::livestock::{AgeStage, Livestock};
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, LivestockAnimal, LivestockNeed};
use rsf_proto::generated::unityengine::Vector3;

use super::world_env::{Outputs, WorldEnv};
use crate::entity::Networkable;
use crate::entity::save::SaveInfo;
use crate::entity::saved::Restored;
use crate::truth::Prefabs;

/// Only `Livestock::save` drives a `WorldEnv` as its `PersistEnv`; the host writes timers and
/// familiarity itself, and runs Load/DoServerDestroy as `livestock::load` / `lifecycle::on_destroy`.
impl PersistEnv for WorldEnv<'_> {
    fn save_timers(&mut self) {}
    fn save_familiarity(&mut self, _saved: &mut Saved) {}
    fn load_timers(&mut self) {
        unreachable!("livestock::load runs the timers' Load")
    }
    fn load_familiarity(&mut self, _saved: &Saved) {
        unreachable!("familiarity loads from the record")
    }
    fn release_leader_speed(&mut self) {
        unreachable!("lifecycle::on_destroy runs DoServerDestroy")
    }
    fn leave_needs_queue(&mut self) {
        unreachable!("lifecycle::on_destroy runs DoServerDestroy")
    }
    fn base_do_server_destroy(&mut self) {
        unreachable!("lifecycle::on_destroy runs DoServerDestroy")
    }
}

fn proto_of(s: &Saved) -> LivestockAnimal {
    let [x, y, z] = s.home_position;
    LivestockAnimal {
        needs: s.needs.iter().flatten().map(|&(need_value, need_tick)| LivestockNeed { need_value, need_tick }).collect(),
        mother: NetworkableId(s.mother),
        father: NetworkableId(s.father),
        generation: s.generation,
        name_locale: s.name_locale.clone(),
        line_stem: s.line_stem.clone(),
        heir_named: s.heir_named,
        home_position: Vector3 { x, y, z },
        breeding_paused: s.breeding_paused,
        ..Default::default()
    }
}

/// [`proto_of`]'s inverse: the record as `Load` reads it.
pub(super) fn saved_of(r: &LivestockAnimal) -> Saved {
    let Vector3 { x, y, z } = r.home_position;
    Saved {
        needs: Some(r.needs.iter().map(|n| (n.need_value, n.need_tick)).collect()),
        mother: r.mother.0,
        father: r.father.0,
        generation: r.generation,
        name_locale: r.name_locale.clone(),
        line_stem: r.line_stem.clone(),
        heir_named: r.heir_named,
        home_position: [x, y, z],
        breeding_paused: r.breeding_paused,
    }
}

/// port: Rust.Ai.Gen2.LivestockAnimal.Save — `livestockAnimal` only `if (info.forDisk)`: the network form has none.
#[crate::probe::hit]
pub fn save(info: SaveInfo, msg: &mut ProtoEntity) {
    if !info.for_disk {
        msg.livestock_animal = None;
    }
}

/// What a fresh FSM's owner `l` is before its first tick: `e`'s prefab stage and species, its sync
/// vars, its record's `Load` (home, parents, aging). `needs` stay the world's.
pub fn load_owner(world: &World, e: Entity, l: &mut Livestock) {
    let info = world.get::<Networkable>(e).and_then(|n| world.get_resource::<Prefabs>()?.get(n.prefab_id));
    if let Some(f) = info.and_then(|i| i.fields.livestock.as_ref()) {
        l.age = if f.infant { AgeStage::Infant } else { AgeStage::Adult };
        l.species = f.species;
    }
    // TODO(exact): LeadingPlayer too, once the FSM's owner follows its later changes (lead.rs)
    let vars = super::sync::of(world, e);
    l.is_male = vars.is_male;
    l.home_tc = (vars.home_tc != 0).then_some(vars.home_tc);
    if let Some(r) = world.get::<Restored>(e).and_then(|r| r.0.livestock_animal.as_deref()) {
        let needs = l.needs.clone();
        l.load_saved(&saved_of(r));
        l.needs = needs;
        l.is_curious = r.curious;
        l.decay_started = r.decay_started;
    }
}

/// `l`'s disk record onto `e`'s (`Restored`), the fields its `ServerInit` set.
pub fn write(world: &mut World, e: Entity, l: &Livestock) {
    let mut env = WorldEnv { world, e, night: false, writes: false, pre_spawn: true, out: Outputs::default() };
    let Some(saved) = l.save(&mut env, true) else { return };
    if let Some(mut r) = world.get_mut::<Restored>(e) {
        r.0.livestock_animal = Some(Box::new(proto_of(&saved)));
    }
}

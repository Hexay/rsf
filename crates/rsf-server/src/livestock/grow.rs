//! `LivestockAnimal.GrowIntoAdult`: an infant replaced by its species' adult prefab
//! (`ReplaceWith`), its state handed over (`TransferStateTo`: rsf-ai `transfer`, the host's parts here).

use bevy_ecs::prelude::*;
use rsf_ai::livestock::Livestock;
use rsf_ai::livestock::transfer::TransferEnv;

use super::world_env::{Outputs, WorldEnv};
use crate::entity::bounds::StoredRotation;
use crate::entity::saved::Restored;
use crate::entity::{Networkable, Transform};
use crate::math::Vec3;
use crate::truth::Prefabs;

fn now(world: &World) -> f32 {
    world.resource::<crate::sim::SimTime>().seconds()
}

/// port: Rust.Ai.Gen2.LivestockAnimal.get_AdultForm — `Species.AdultFor(IsMale)`'s path; None =
/// no species, no livestockspecies.json entry, or an invalid ref (`HasAdultForm` false).
#[crate::probe::hit]
pub(super) fn adult_form(world: &World, e: Entity) -> Option<String> {
    let male = super::sync::of(world, e).is_male;
    species(world, e)?.adult_for(male).map(str::to_owned)
}

/// `e`'s prefab `Species`, as livestockspecies.json has it (None: no species, or no entry).
pub(super) fn species(world: &World, e: Entity) -> Option<&crate::truth::livestock_species::LivestockSpecies> {
    let prefabs = world.get_resource::<Prefabs>()?;
    let species = prefabs.get(world.get::<Networkable>(e)?.prefab_id)?.fields.livestock.as_ref()?.species?;
    prefabs.livestock_species.get(&species)
}

/// port: Rust.Ai.Gen2.LivestockAnimal.GrowIntoAdult — `ReplaceWith(AdultForm.resourcePath, GrowEffect)`:
/// the adult, None = no adult form or the replacement failed (null).
#[crate::probe::hit]
pub(super) fn grow_into_adult(world: &mut World, e: Entity) -> Option<Entity> {
    let path = adult_form(world, e)?;
    replace_with(world, e, &path)
}

/// port: Rust.Ai.Gen2.LivestockAnimal.ReplaceWith — CreateEntity at the old pose, its parent
/// (world pose kept), OwnerID and skinID, `Spawn`, TransferStateTo, `SendNetworkUpdateImmediate`,
/// then the old one's `Kill`. Gotcha: GrowEffect is unset on every 26139947 livestock prefab
/// (entities.json), so no effect runs.
#[crate::probe::hit]
fn replace_with(world: &mut World, e: Entity, path: &str) -> Option<Entity> {
    let prefab = world.resource::<Prefabs>().id_of(path);
    let Some(prefab) = prefab.filter(|&p| world.resource::<Prefabs>().get(p).is_some_and(|i| i.fields.livestock.is_some())) else {
        tracing::error!(target: "rsf_server::validate", "livestock {e:?}: '{path}' is not a LivestockAnimal; aborting replacement");
        return None;
    };
    let old = state(world, e)?;
    let position = world.get::<Transform>(e)?.position;
    let stored = StoredRotation::new(crate::entity::bounds::transform_rotation(world, e));
    let next = crate::entity::spawn::create_prefab_with(world, None, prefab, position, stored.euler, Vec3::new(1.0, 1.0, 1.0), stored)?;
    if let Some(parent) = crate::children::parent_of(world, e) {
        crate::children::parenting::set_parent(world, next, Some(parent), 0, true, false);
    }
    let owner = crate::entity::state_port::owner_id(world, e);
    crate::entity::state_port::set_owner_id(world, next, owner);
    set_skin_id(world, next, skin_id(world, e));
    crate::entity::spawn::finish_entity(world, next);
    transfer_state_to(world, e, next, &old);
    crate::entity::network::send_network_update_immediate(world, next);
    crate::entity::kill::kill(world, e);
    Some(next)
}

fn skin_id(world: &World, e: Entity) -> u64 {
    world.get::<Restored>(e).and_then(|r| r.0.base_entity.as_deref()).map_or(0, |b| b.skinid)
}

fn set_skin_id(world: &mut World, e: Entity, skin: u64) {
    if let Some(mut r) = world.get_mut::<Restored>(e) {
        r.0.base_entity.get_or_insert_with(Default::default).skinid = skin;
    }
}

/// An animal as `TransferStateTo` reads it: its record's `Load` fields (lineage, parents, home,
/// condition), then [`super::lifecycle::live`]'s current ones, and `IsCurious`.
fn state(world: &mut World, e: Entity) -> Option<Livestock> {
    let saved = record(world, e).map(super::record::saved_of);
    let curious = record(world, e).is_some_and(|r| r.curious);
    let mut l = super::lifecycle::live(world, e)?;
    let needs = l.needs.clone();
    if let Some(s) = &saved {
        l.load_saved(s);
    }
    l.needs = needs;
    l.is_curious = curious;
    Some(l)
}

fn record(world: &World, e: Entity) -> Option<&rsf_proto::generated::protobuf::LivestockAnimal> {
    world.get::<Restored>(e)?.0.livestock_animal.as_deref()
}

/// port: Rust.Ai.Gen2.LivestockAnimal.TransferStateTo — rsf-ai's on `next` as its `Spawn` left it,
/// in `next`'s draw scope; then its sync vars (autosave bytes + the queued ids), record and timers.
#[crate::probe::hit]
fn transfer_state_to(world: &mut World, e: Entity, next: Entity, old: &Livestock) {
    let cv = super::convars::of(world);
    let fraction = crate::combat::health_port::health_fraction(world, e);
    let sheep = world.get::<Networkable>(next).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id)).is_some_and(|i| i.is("Sheep"));
    let uid = world.get::<Networkable>(next).map(|n| n.id.0);
    let night = crate::metabolism::sun::is_night(world);
    crate::rand::with_scope(world, uid, |world| {
        let Some(mut n) = state(world, next) else { return };
        let out = Outputs { replacing: Some(e), ..Default::default() };
        let mut env = WorldEnv { world, e: next, night, writes: true, pre_spawn: false, out };
        old.transfer_state_to(&mut n, fraction, &mut env, &cv);
        let out = env.out;
        let timers = out.timers.clone();
        super::init::write_sync_vars(world, next, &n, sheep, out);
        super::record::write(world, next, &n);
        set_record_flags(world, next, n.decay_started, n.is_curious);
        super::init::start_timers(world, next, &timers);
    });
}

/// `DecayStarted` and `IsCurious` onto `e`'s record (`record::write` carries neither).
fn set_record_flags(world: &mut World, e: Entity, decay_started: bool, curious: bool) {
    if let Some(mut r) = world.get_mut::<Restored>(e)
        && let Some(l) = r.0.livestock_animal.as_deref_mut()
    {
        l.decay_started = decay_started;
        l.curious = curious;
    }
}

impl TransferEnv for WorldEnv<'_> {
    fn set_leading_as_old(&mut self) {
        let Some(old) = self.out.replacing else { return };
        let leading = crate::base::flags::has(self.world, old, super::lead::LEADING);
        super::herd::set_networked_flag(self.world, self.e, super::lead::LEADING, leading);
    }
    // ours mounts no NPC (lead.rs): `Mount` is null and `leaderBeforeMount` never set
    fn hand_over_mount(&mut self) {}
    /// Registration order (`timers::REGISTERED`): pregnancy and breed cooldown never run in ours,
    /// age does not carry (`carryOnReplace = false`), then dung and milk.
    fn copy_timers(&mut self) {
        let Some(old) = self.out.replacing else { return };
        let now = now(self.world);
        super::dung::TIMER.copy(self.world, old, self.e, now);
        super::milk::copy_timer(self.world, old, self.e, now);
    }
    fn copy_acquaintances(&mut self) {
        let Some(old) = self.out.replacing else { return };
        // familiarity stamps are vanilla's Time.time (familiarity.rs)
        let now = crate::clocks::vanilla::time(self.world) as f32;
        super::familiarity::copy_acquaintances_to(self.world, old, self.e, now);
    }
}

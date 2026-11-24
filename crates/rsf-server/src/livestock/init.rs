//! `LivestockAnimal.ServerInit` and its subclasses' on a fresh spawn, the part whose inputs are
//! exact on the default path (a loaded animal keeps its saved flags, as `entity::init_flags`).

use bevy_ecs::prelude::*;
use rsf_ai::livestock::SexForm;

use crate::base::flags;
use crate::entity::Networkable;
use crate::truth::Prefabs;

/// `Cow.MilkReady` / `Sheep.ShearReady`.
const RESERVED9: i32 = flags::RESERVED9;

/// port: Sheep.ServerInit — `SyncShearReady`: ShearReady = `ShornQuadrants != 15`; a fresh sheep's are 0.
/// port: Cow.ServerInit — `SetMilkReady(IsFemale)`; every cow prefab's `Form` fixes the sex.
///
/// TODO(exact): the rest of `LivestockAnimal.ServerInit` (IsMale for Form Either, Genes,
/// AnimalName, the age/dung/sleep timers, IsCurious) draws at sites the capture doesn't hook, so
/// none of it (nor the syncVars) is sent: in order `LivestockAnimal.ServerInit`,
/// `LivestockGenome.RollAllele` ×10 + `RollMarker` ×2, `LivestockAnimal.TryGrantSpecial` (+
/// `PickSpecial`, `ApplyGenes`), `LivestockAnimal.RollAnimalName`, `LivestockLocaleWeights.PickFrom`,
/// `LivestockAnimal.DrawFrom`, `LivestockAnimal.StartAgeTimer`, `LivestockAnimal.StartDungTimer`,
/// `LivestockAnimal.InitSleep`, `LivestockAnimal.InitFamiliarity` (research/ai/livestock.md § Open).
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    if world.contains_resource::<crate::stability::LoadingSave>() {
        return;
    }
    let Some(info) = world.get::<Networkable>(e).and_then(|n| world.get_resource::<Prefabs>()?.get(n.prefab_id)) else { return };
    let Some(f) = info.fields.livestock.as_ref() else { return };
    let ready = if info.is("Sheep") {
        true
    } else if info.is("Cow") && f.form != SexForm::Either {
        f.form == SexForm::Female
    } else {
        return;
    };
    // the scope's SendNetworkUpdate returns before Spawn's send (`!isSpawned`): a local write
    flags::set_local(world, e, RESERVED9, ready);
}

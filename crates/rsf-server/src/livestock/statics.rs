//! `LivestockAnimal`'s mutable statics, on [`crate::populate::tick::PopulationTick`] (every world
//! has it): `populationBySpecies`, `LivestockNames`' pack cache with `LivestockLocaleWeights`'
//! tally, the specials' living/discovered/queued, `NeedsQueue` and `Translate.allServerLanguages`. The specials
//! table itself is truth (`Prefabs::livestock_specials`), lent in for a call.

use bevy_ecs::prelude::*;
use rsf_ai::livestock::Population;
use rsf_ai::livestock::names::Names;
use rsf_ai::livestock::specials::Specials;

use crate::populate::tick::PopulationTick;
use crate::truth::Prefabs;

#[derive(Debug, Default)]
pub struct LivestockStatics {
    pub population: Population,
    pub names: Names,
    pub specials: Specials,
    pub needs_queue: crate::clocks::needs::NeedsQueue,
    /// truth translations.json's `languages`, read on first use (empty without the file).
    languages: Option<Vec<String>>,
}

impl LivestockStatics {
    /// `Translate.allServerLanguages` (`InitServerTranslations`).
    pub fn languages(&mut self, world: &World) -> Vec<String> {
        self.languages
            .get_or_insert_with(|| {
                let path = world.resource::<crate::config::ServerConfig>().truth.join("translations.json");
                let v = std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok());
                v.as_ref().and_then(|v| v.get("languages")?.as_array()).map_or_else(Vec::new, |a| a.iter().filter_map(|s| s.as_str().map(str::to_owned)).collect())
            })
            .clone()
    }
}

/// Runs `f` over the statics (taken out of the world for the call, the specials table lent in);
/// `None` without a [`PopulationTick`].
pub fn with<R>(world: &mut World, f: impl FnOnce(&mut World, &mut LivestockStatics) -> R) -> Option<R> {
    let mut s = std::mem::take(&mut world.get_resource_mut::<PopulationTick>()?.1);
    s.specials.table = world.get_resource::<Prefabs>().and_then(|p| p.livestock_specials.clone());
    let r = f(world, &mut s);
    s.specials.table = None;
    if let Some(mut t) = world.get_resource_mut::<PopulationTick>() {
        t.1 = s;
    }
    Some(r)
}

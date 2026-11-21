//! `LivestockSpecialTable` and `LivestockAnimal`'s specials: named animals with forced genes that a
//! population spawn can turn up as (or a command queues), at most one living per name.

use std::collections::{HashMap, HashSet};

use super::genome::{self, Allele};
use super::names::Names;
use super::{Convars, Gene, LifeEnv, Livestock, LivestockEnv, SexForm, Species};

/// `ForcedGene`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ForcedGene {
    pub gene: Gene,
    pub first: Allele,
    pub second: Allele,
}

/// `LivestockSpecial` (null array entries are None).
#[derive(Debug, Clone, PartialEq)]
pub struct Special {
    pub name: Option<String>,
    pub species: Option<Vec<Option<Species>>>,
    pub sex: SexForm,
    pub genes: Option<Vec<Option<ForcedGene>>>,
    pub allow_bad_genes: bool,
    pub weight: f32,
}

/// `LivestockSpecialTable` (the asset; `Instance` null = the host has none).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SpecialTable {
    pub entries: Option<Vec<Option<Special>>>,
}

impl SpecialTable {
    /// port: Rust.Ai.Gen2.LivestockSpecialTable.Find
    pub fn find(&self, name: Option<&str>) -> Option<&Special> {
        let name = name.filter(|n| !n.is_empty())?;
        self.entries.as_ref()?.iter().flatten().find(|s| s.name.as_deref() == Some(name))
    }
}

/// `LivestockAnimal.livingSpecials` / `discoveredSpecials` / `queuedSpecial` / `eligibleSpecials`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Specials {
    pub table: Option<SpecialTable>,
    pub living: HashMap<String, u64>,
    // TODO(exact): DiscoveredSpecialNames copies the HashSet in .NET slot order (rsf_nav::dict).
    pub discovered: HashSet<String>,
    pub queued: Option<Special>,
    pub eligible: Vec<bool>,
}

impl Specials {
    /// port: Rust.Ai.Gen2.LivestockSpecialTable.get_Instance (the host loads the asset into `table`).
    pub fn instance(&self) -> Option<&SpecialTable> {
        self.table.as_ref()
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.QueueNext
    pub fn queue_next(&mut self, special: Option<Special>) {
        self.queued = special;
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.IsSpecialDiscovered
    pub fn is_special_discovered(&self, name: Option<&str>) -> bool {
        name.is_some_and(|n| !n.is_empty() && self.discovered.contains(n))
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.DiscoveredSpecialNames
    pub fn discovered_special_names(&self) -> Vec<String> {
        // TODO(exact): HashSet<string>.CopyTo is .NET slot order; this is Rust's hash order.
        self.discovered.iter().cloned().collect()
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.LoadDiscoveredSpecials
    pub fn load_discovered_specials(&mut self, names: Option<&[Option<String>]>) {
        self.discovered.clear();
        for n in names.into_iter().flatten().flatten() {
            if !n.is_empty() {
                self.discovered.insert(n.clone());
            }
        }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.FindLivingSpecial
    pub fn find_living_special(&self, env: &mut impl LifeEnv, name: Option<&str>) -> Option<u64> {
        let id = *self.living.get(name.filter(|n| !n.is_empty())?)?;
        if !env.entity_exists(id) || env.is_destroyed(id) || env.is_dead(id) {
            return None;
        }
        Some(id)
    }
}

impl Livestock {
    /// port: Rust.Ai.Gen2.LivestockAnimal.SpecialIdentity
    pub fn special_identity<'a>(&self, specials: &'a Specials) -> Option<&'a Special> {
        specials.table.as_ref()?.find(self.animal_name.as_deref())
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.RememberSpecial
    pub(super) fn remember_special(&self, env: &impl LivestockEnv, specials: &mut Specials, name: Option<&str>, discovered: bool) {
        let Some(name) = name.filter(|n| !n.is_empty()) else { return };
        if specials.table.as_ref().and_then(|t| t.find(Some(name))).is_none() {
            return;
        }
        specials.living.insert(name.to_string(), env.own_id());
        if discovered {
            specials.discovered.insert(name.to_string());
        }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.ForgetSpecial(string)
    pub fn forget_special(&self, env: &impl LivestockEnv, specials: &mut Specials, name: Option<&str>) {
        let Some(name) = name.filter(|n| !n.is_empty()) else { return };
        if specials.living.get(name) == Some(&env.own_id()) {
            specials.living.remove(name);
        }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.Fits
    pub fn fits(&self, special: Option<&Special>) -> bool {
        let Some(s) = special.filter(|s| s.name.as_deref().is_some_and(|n| !n.is_empty())) else { return false };
        if s.sex != SexForm::Either && (s.sex == SexForm::Male) != self.is_male {
            return false;
        }
        match &s.species {
            None => true,
            Some(v) if v.is_empty() => true,
            Some(v) => v.iter().flatten().any(|&sp| Some(sp) == self.species),
        }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.TakeQueued
    fn take_queued(&self, env: &mut impl LifeEnv, specials: &mut Specials) -> Option<Special> {
        let s = specials.queued.take()?;
        if !self.fits(Some(&s)) || specials.find_living_special(env, s.name.as_deref()).is_some() {
            return None;
        }
        Some(s)
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.PickSpecial
    fn pick_special(&self, env: &mut impl LifeEnv, specials: &mut Specials) -> Option<Special> {
        let entries = specials.table.as_ref()?.entries.clone().unwrap_or_default();
        if specials.eligible.len() < entries.len() {
            specials.eligible = vec![false; entries.len()];
        }
        let mut total = 0.0f32;
        let mut result = None;
        for (i, e) in entries.iter().enumerate() {
            let ok = e.as_ref().is_some_and(|s| {
                s.weight > 0.0 && self.fits(Some(s)) && specials.find_living_special(env, s.name.as_deref()).is_none()
            });
            specials.eligible[i] = ok;
            if ok {
                total += e.as_ref().map_or(0.0, |s| s.weight);
                result = e.clone();
            }
        }
        if total <= 0.0 {
            return None;
        }
        let mut r = (f64::from(env.draw_value("LivestockAnimal.PickSpecial")) * f64::from(total)) as f32;
        for (j, e) in entries.iter().enumerate() {
            if specials.eligible[j] {
                let s = e.as_ref()?;
                r -= s.weight;
                if r <= 0.0 {
                    return Some(s.clone());
                }
            }
        }
        result
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.ApplyGenes
    fn apply_genes(&mut self, env: &mut impl LifeEnv, special: &Special) {
        let mut g = self.genes;
        for f in special.genes.iter().flatten().flatten() {
            g = genome::with_pair(g, f.gene, f.first, f.second);
            self.set_genes(env, g);
        }
        let a = genome::roll_marker(env);
        let mut b = genome::roll_marker(env);
        if b == a {
            b = (a + 1 + env.draw_int("LivestockAnimal.ApplyGenes", 0, 15)) % 16;
        }
        let g = genome::with_markers(self.genes, a, b);
        self.set_genes(env, g);
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.Apply
    fn apply_special(&mut self, env: &mut impl LifeEnv, names: &mut Names, specials: &mut Specials, cv: &Convars, special: &Special, by_command: bool) {
        self.set_animal_name(env, special.name.clone());
        let house = names.house_locale(env, cv);
        self.found_line(Some(house));
        self.remember_special(env, specials, special.name.as_deref(), !by_command);
        self.apply_genes(env, special);
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.TryGrantSpecial
    pub fn try_grant_special(&mut self, env: &mut impl LifeEnv, names: &mut Names, specials: &mut Specials, cv: &Convars) {
        if env.is_loading_save() {
            return;
        }
        if specials.table.as_ref().and_then(|t| t.entries.as_ref()).is_none_or(Vec::is_empty) {
            return;
        }
        let queued = self.take_queued(env, specials);
        let by_command = queued.is_some();
        let special = match queued {
            Some(s) => Some(s),
            None => {
                if !env.is_population_spawn() || env.draw_value("LivestockAnimal.TryGrantSpecial") >= cv.special_chance {
                    return;
                }
                self.pick_special(env, specials)
            }
        };
        if let Some(s) = special {
            self.apply_special(env, names, specials, cv, &s, by_command);
        }
    }
}

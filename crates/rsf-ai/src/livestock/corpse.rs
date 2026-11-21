//! `LivestockCorpse`: the dead animal's genes, name, sex and shorn fleece as autosaved sync vars
//! (ids 0–3), copied from the animal by `ServerInitCorpse` with its leftover fleece yield.

use super::produce::Fleece;
use super::shear::{self, ItemAmount, ShearParams};
use super::sync::SyncQueue;
use super::{Convars, Livestock};
use crate::animal::syncvars::{self as sv, SyncBase, SyncRead};

/// `LivestockCorpse.__sync_*`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LivestockCorpse {
    pub genes: i32,
    pub animal_name: Option<String>,
    pub is_male: bool,
    pub shorn_fleece: i32,
}

/// The animal `ServerInitCorpse` is handed (`pr is LivestockAnimal`); `sheep` = a `Sheep`'s
/// fleece and shear items.
pub struct DeadAnimal<'a> {
    pub animal: &'a Livestock,
    pub sheep: Option<(&'a Fleece, &'a ShearParams)>,
}

/// port: Rust.Ai.Gen2.LivestockCorpse.__GetWeaverID
pub fn corpse_weaver_id(property: &str) -> u8 {
    match property {
        "Genes" => 0,
        "AnimalName" => 1,
        "IsMale" => 2,
        "ShornFleece" => 3,
        _ => u8::MAX,
    }
}

fn set<T: PartialEq>(field: &mut T, value: T, name: &str, q: &mut impl SyncQueue) {
    if *field != value {
        *field = value;
        q.queue_sync_var(corpse_weaver_id(name));
    }
}

impl LivestockCorpse {
    /// port: Rust.Ai.Gen2.LivestockCorpse.set_Genes
    pub fn set_genes(&mut self, q: &mut impl SyncQueue, v: i32) {
        set(&mut self.genes, v, "Genes", q);
    }

    /// port: Rust.Ai.Gen2.LivestockCorpse.set_AnimalName
    pub fn set_animal_name(&mut self, q: &mut impl SyncQueue, v: Option<String>) {
        set(&mut self.animal_name, v, "AnimalName", q);
    }

    /// port: Rust.Ai.Gen2.LivestockCorpse.set_IsMale
    pub fn set_is_male(&mut self, q: &mut impl SyncQueue, v: bool) {
        set(&mut self.is_male, v, "IsMale", q);
    }

    /// port: Rust.Ai.Gen2.LivestockCorpse.set_ShornFleece
    pub fn set_shorn_fleece(&mut self, q: &mut impl SyncQueue, v: i32) {
        set(&mut self.shorn_fleece, v, "ShornFleece", q);
    }

    /// port: Rust.Ai.Gen2.LivestockCorpse.ServerInitCorpse — after `base.ServerInitCorpse(…)`;
    /// `dispenser` = `GetComponent<ResourceDispenser>().containedItems` (None = no dispenser).
    pub fn server_init_corpse(&mut self, q: &mut impl SyncQueue, cv: &Convars, pr: Option<DeadAnimal>, dispenser: Option<&mut Vec<ItemAmount>>) {
        let Some(d) = pr else { return };
        let a = d.animal;
        self.set_genes(q, a.genes);
        self.set_animal_name(q, a.animal_name.clone());
        self.set_is_male(q, a.is_male);
        let shorn = d.sheep.map_or_else(shear::base_shorn_fleece, |(f, _)| f.shorn_fleece());
        self.set_shorn_fleece(q, shorn);
        match d.sheep {
            Some((f, p)) => f.add_corpse_yield(a, cv, p, dispenser),
            None => shear::base_add_corpse_yield(dispenser),
        }
    }

    /// port: Rust.Ai.Gen2.LivestockCorpse.WriteSyncVar
    pub fn write_sync_var(&self, env: &mut impl SyncBase, id: u8, out: &mut Vec<u8>) -> bool {
        const NAMES: [&str; 4] = ["Genes", "AnimalName", "IsMale", "ShornFleece"];
        let Some(name) = NAMES.get(usize::from(id)) else { return env.base_write_sync_var(id, out) };
        sv::trace_write(env, name);
        match id {
            0 => sv::write_i32(out, self.genes),
            1 => sv::write_string(out, self.animal_name.as_deref()),
            2 => sv::write_bool(out, self.is_male),
            _ => sv::write_i32(out, self.shorn_fleece),
        }
        true
    }

    /// port: Rust.Ai.Gen2.LivestockCorpse.OnSyncVar
    pub fn on_sync_var(&mut self, env: &mut impl SyncBase, id: u8, r: &mut dyn SyncRead, from_auto_save: bool) -> bool {
        match id {
            0 => sv::read_into(env, "Genes", r.int32(), &mut self.genes),
            1 => sv::read_into(env, "AnimalName", r.string().map(Some), &mut self.animal_name),
            2 => sv::read_into(env, "IsMale", r.bool(), &mut self.is_male),
            3 => sv::read_into(env, "ShornFleece", r.int32(), &mut self.shorn_fleece),
            _ => return env.base_on_sync_var(id, r, from_auto_save),
        };
        true
    }

    /// port: Rust.Ai.Gen2.LivestockCorpse.WriteAutoSaveSyncVars
    pub fn write_autosave(&self, env: &mut impl SyncBase, out: &mut Vec<u8>) {
        env.base_write_autosave(out);
        for id in 0..=3 {
            self.write_sync_var(env, id, out);
        }
    }

    /// port: Rust.Ai.Gen2.LivestockCorpse.ReadAutoSaveSyncVars
    pub fn read_autosave(&mut self, env: &mut impl SyncBase, r: &mut dyn SyncRead) {
        env.base_read_autosave(r);
        for id in 0..=3 {
            self.on_sync_var(env, id, r, true);
        }
    }

    /// port: Rust.Ai.Gen2.LivestockCorpse.AutoSaveSyncVars
    pub fn auto_save(&self, env: &mut impl SyncBase, buffer: &mut Vec<u8>) -> Vec<u8> {
        let mut w = Vec::new();
        self.write_autosave(env, &mut w);
        sv::autosave_buffer(&w, buffer)
    }

    /// port: Rust.Ai.Gen2.LivestockCorpse.AutoLoadSyncVars
    pub fn auto_load(&mut self, env: &mut impl SyncBase, sync_vars: Option<&mut dyn SyncRead>) -> bool {
        let has = sync_vars.is_some();
        sv::auto_load(has, || {
            if let Some(r) = sync_vars {
                self.read_autosave(env, r);
            }
        })
    }

    /// port: Rust.Ai.Gen2.LivestockCorpse.ResetSyncVars
    pub fn reset_sync_vars(&mut self, env: &mut impl SyncBase) {
        env.base_reset_sync_vars();
        *self = Self::default();
    }
}

/// port: Rust.Ai.Gen2.LivestockCorpse.ShouldInvalidateCache
pub fn corpse_should_invalidate_cache(env: &impl SyncBase, id: u8) -> bool {
    id <= 3 || env.base_should_invalidate_cache(id)
}

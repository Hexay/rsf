//! `LivestockAnimal`'s (ids 0–6) and `Sheep`'s (id 7) weaver overrides: `WriteSyncVar`, `OnSyncVar`
//! with its hooks, and the autosave round trip. Every var is `Autosave = true`. See
//! [`crate::animal::syncvars`] for the encodings.

use super::produce::{Fleece, sheep_weaver_id};
use super::specials::Specials;
use super::{Livestock, LivestockEnv};
use crate::animal::syncvars::{self as sv, SyncBase, SyncRead};

/// An `EntityRef` read (uid 0 = unset).
fn entity(r: &mut dyn SyncRead) -> Option<Option<u64>> {
    r.entity_id().map(|id| (id != 0).then_some(id))
}

/// `LivestockAnimal` + `Sheep`'s base (`BaseNPC2`'s chain) as the overrides need it.
pub trait LivestockSyncEnv: SyncBase + LivestockEnv {
    fn is_server(&self) -> bool;
}

impl Livestock {
    /// port: Rust.Ai.Gen2.LivestockAnimal.WriteSyncVar
    pub fn write_sync_var(&self, env: &mut impl SyncBase, id: u8, out: &mut Vec<u8>) -> bool {
        const NAMES: [&str; 7] = ["IsMale", "PregnantPartner", "AnimalName", "LeadingPlayer", "HomeTc", "Genes", "PregnantPartnerGenes"];
        let Some(name) = NAMES.get(usize::from(id)) else { return env.base_write_sync_var(id, out) };
        sv::trace_write(env, name);
        match id {
            0 => sv::write_bool(out, self.is_male),
            1 => sv::write_entity(out, self.pregnant_partner),
            2 => sv::write_string(out, self.animal_name.as_deref()),
            3 => sv::write_entity(out, self.leading_player),
            4 => sv::write_entity(out, self.home_tc),
            5 => sv::write_i32(out, self.genes),
            _ => sv::write_i32(out, self.pregnant_partner_genes),
        }
        true
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.OnSyncVar_IsMale
    /// port: Rust.Ai.Gen2.LivestockAnimal.OnSyncVar_LeadingPlayer
    /// port: Rust.Ai.Gen2.LivestockAnimal.OnSyncVar_Genes
    /// Empty hooks.
    fn on_sync_var_empty() {}

    /// port: Rust.Ai.Gen2.LivestockAnimal.OnSyncVar_AnimalName
    fn on_sync_var_animal_name(&self, env: &impl LivestockSyncEnv, specials: &mut Specials, old: Option<&str>, new: Option<&str>) {
        if env.is_server() {
            self.forget_special(env, specials, old);
            self.remember_special(env, specials, new, false);
        }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.OnSyncVar
    pub fn on_sync_var(&mut self, env: &mut impl LivestockSyncEnv, specials: &mut Specials, id: u8, r: &mut dyn SyncRead, from_auto_save: bool) -> bool {
        match id {
            0 => {
                if sv::read_into(env, "IsMale", r.bool(), &mut self.is_male) {
                    Self::on_sync_var_empty();
                }
            }
            1 => {
                sv::read_into(env, "PregnantPartner", entity(r), &mut self.pregnant_partner);
            }
            2 => {
                let old = self.animal_name.clone();
                if sv::read_into(env, "AnimalName", r.string().map(Some), &mut self.animal_name) {
                    let old = if from_auto_save { None } else { old };
                    self.on_sync_var_animal_name(env, specials, old.as_deref(), self.animal_name.as_deref());
                }
            }
            3 => {
                if sv::read_into(env, "LeadingPlayer", entity(r), &mut self.leading_player) {
                    Self::on_sync_var_empty();
                }
            }
            4 => {
                sv::read_into(env, "HomeTc", entity(r), &mut self.home_tc);
            }
            5 => {
                if sv::read_into(env, "Genes", r.int32(), &mut self.genes) {
                    Self::on_sync_var_empty();
                }
            }
            6 => {
                sv::read_into(env, "PregnantPartnerGenes", r.int32(), &mut self.pregnant_partner_genes);
            }
            _ => return env.base_on_sync_var(id, r, from_auto_save),
        }
        true
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.WriteAutoSaveSyncVars
    pub fn write_autosave(&self, env: &mut impl SyncBase, out: &mut Vec<u8>) {
        env.base_write_autosave(out);
        for id in 0..=6 {
            self.write_sync_var(env, id, out);
        }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.ReadAutoSaveSyncVars
    pub fn read_autosave(&mut self, env: &mut impl LivestockSyncEnv, specials: &mut Specials, r: &mut dyn SyncRead) {
        env.base_read_autosave(r);
        for id in 0..=6 {
            self.on_sync_var(env, specials, id, r, true);
        }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.AutoSaveSyncVars
    /// `baseEntity.syncVars` (always written).
    pub fn auto_save(&self, env: &mut impl SyncBase, buffer: &mut Vec<u8>) -> Vec<u8> {
        let mut w = Vec::new();
        self.write_autosave(env, &mut w);
        sv::autosave_buffer(&w, buffer)
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.AutoLoadSyncVars
    pub fn auto_load(&mut self, env: &mut impl LivestockSyncEnv, specials: &mut Specials, sync_vars: Option<&mut dyn SyncRead>) -> bool {
        let has = sync_vars.is_some();
        sv::auto_load(has, || {
            if let Some(r) = sync_vars {
                self.read_autosave(env, specials, r);
            }
        })
    }
}

impl Fleece {
    /// port: Rust.Ai.Gen2.Sheep.get_ShornQuadrants
    pub fn shorn_quadrants(&self) -> i32 {
        self.shorn_quadrants
    }

    /// port: Rust.Ai.Gen2.Sheep.OnSyncVar_ShornQuadrants
    /// Empty hook.
    fn on_sync_var_shorn_quadrants() {}

    /// port: Rust.Ai.Gen2.Sheep.WriteSyncVar
    pub fn write_sync_var(&self, a: &Livestock, env: &mut impl SyncBase, id: u8, out: &mut Vec<u8>) -> bool {
        if id == sheep_weaver_id("ShornQuadrants") {
            sv::trace_write(env, "ShornQuadrants");
            sv::write_i32(out, self.shorn_quadrants);
            return true;
        }
        a.write_sync_var(env, id, out)
    }

    /// port: Rust.Ai.Gen2.Sheep.OnSyncVar
    pub fn on_sync_var(&mut self, a: &mut Livestock, env: &mut impl LivestockSyncEnv, specials: &mut Specials, id: u8, r: &mut dyn SyncRead, from_auto_save: bool) -> bool {
        if id == 7 {
            if sv::read_into(env, "ShornQuadrants", r.int32(), &mut self.shorn_quadrants) {
                Self::on_sync_var_shorn_quadrants();
            }
            return true;
        }
        a.on_sync_var(env, specials, id, r, from_auto_save)
    }

    /// port: Rust.Ai.Gen2.Sheep.WriteAutoSaveSyncVars
    pub fn write_autosave(&self, a: &Livestock, env: &mut impl SyncBase, out: &mut Vec<u8>) {
        a.write_autosave(env, out);
        self.write_sync_var(a, env, 7, out);
    }

    /// port: Rust.Ai.Gen2.Sheep.ReadAutoSaveSyncVars
    pub fn read_autosave(&mut self, a: &mut Livestock, env: &mut impl LivestockSyncEnv, specials: &mut Specials, r: &mut dyn SyncRead) {
        a.read_autosave(env, specials, r);
        self.on_sync_var(a, env, specials, 7, r, true);
    }

    /// port: Rust.Ai.Gen2.Sheep.AutoSaveSyncVars
    pub fn auto_save(&self, a: &Livestock, env: &mut impl SyncBase, buffer: &mut Vec<u8>) -> Vec<u8> {
        let mut w = Vec::new();
        self.write_autosave(a, env, &mut w);
        sv::autosave_buffer(&w, buffer)
    }

    /// port: Rust.Ai.Gen2.Sheep.AutoLoadSyncVars
    pub fn auto_load(&mut self, a: &mut Livestock, env: &mut impl LivestockSyncEnv, specials: &mut Specials, sync_vars: Option<&mut dyn SyncRead>) -> bool {
        let has = sync_vars.is_some();
        sv::auto_load(has, || {
            if let Some(r) = sync_vars {
                self.read_autosave(a, env, specials, r);
            }
        })
    }

    /// port: Rust.Ai.Gen2.Sheep.ResetSyncVars
    pub fn reset_sync_vars(&mut self, a: &mut Livestock) {
        a.reset_sync_vars();
        self.shorn_quadrants = 0;
    }
}

/// port: Rust.Ai.Gen2.Sheep.ShouldInvalidateCache — None = the base's.
pub fn sheep_should_invalidate_cache(id: u8) -> Option<bool> {
    if id == 7 { Some(true) } else { super::sync::should_invalidate_cache(id) }
}

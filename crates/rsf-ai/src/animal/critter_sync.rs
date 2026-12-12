//! `CritterAnimal`'s `AnimalName` (autosaved, id 0) and `Frog`'s `NavTarget` (id 1, not autosaved)
//! weaver overrides, and the critter flag reads.

use super::syncvars::{self, SyncBase, SyncRead};
use super::water::FrogSync;
use crate::livestock::sync::SyncQueue;

/// `BaseEntity.Flags.Reserved8` (`CritterAnimal.Interested`).
pub const INTERESTED: u32 = 0x10000;

/// `CritterAnimal.__sync_AnimalName`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CritterSync {
    pub animal_name: Option<String>,
}

/// port: Rust.Ai.Gen2.CritterAnimal.IsInterested
pub fn is_interested(has_flag: impl Fn(u32) -> bool) -> bool {
    rsf_vectors::cover::hit("Rust.Ai.Gen2.CritterAnimal.IsInterested");
    has_flag(INTERESTED)
}

/// port: Rust.Ai.Gen2.CritterAnimal.__GetWeaverID
pub fn critter_weaver_id(property: &str) -> u8 {
    if property == "AnimalName" { 0 } else { u8::MAX }
}

impl CritterSync {
    /// port: Rust.Ai.Gen2.CritterAnimal.set_AnimalName
    pub fn set_animal_name(&mut self, q: &mut impl SyncQueue, v: Option<String>) {
        if self.animal_name != v {
            self.animal_name = v;
            q.queue_sync_var(critter_weaver_id("AnimalName"));
        }
    }

    /// port: Rust.Ai.Gen2.CritterAnimal.WriteSyncVar
    pub fn write_sync_var(&self, env: &mut impl SyncBase, id: u8, out: &mut Vec<u8>) -> bool {
        if id == 0 {
            syncvars::trace_write(env, "AnimalName");
            syncvars::write_string(out, self.animal_name.as_deref());
            return true;
        }
        env.base_write_sync_var(id, out)
    }

    /// port: Rust.Ai.Gen2.CritterAnimal.OnSyncVar
    pub fn on_sync_var(&mut self, env: &mut impl SyncBase, id: u8, r: &mut dyn SyncRead, from_auto_save: bool) -> bool {
        if id == 0 {
            let v = r.string().map(Some);
            syncvars::read_into(env, "AnimalName", v, &mut self.animal_name);
            return true;
        }
        env.base_on_sync_var(id, r, from_auto_save)
    }

    /// port: Rust.Ai.Gen2.CritterAnimal.WriteAutoSaveSyncVars
    pub fn write_autosave(&self, env: &mut impl SyncBase, out: &mut Vec<u8>) {
        env.base_write_autosave(out);
        self.write_sync_var(env, 0, out);
    }

    /// port: Rust.Ai.Gen2.CritterAnimal.ReadAutoSaveSyncVars
    pub fn read_autosave(&mut self, env: &mut impl SyncBase, r: &mut dyn SyncRead) {
        env.base_read_autosave(r);
        self.on_sync_var(env, 0, r, true);
    }

    /// port: Rust.Ai.Gen2.CritterAnimal.AutoSaveSyncVars
    /// `baseEntity.syncVars` (always written: returns true).
    pub fn auto_save(&self, env: &mut impl SyncBase, buffer: &mut Vec<u8>) -> Vec<u8> {
        let mut w = Vec::new();
        self.write_autosave(env, &mut w);
        syncvars::autosave_buffer(&w, buffer)
    }

    /// port: Rust.Ai.Gen2.CritterAnimal.AutoLoadSyncVars
    pub fn auto_load(&mut self, env: &mut impl SyncBase, sync_vars: Option<&mut dyn SyncRead>) -> bool {
        let has = sync_vars.is_some();
        syncvars::auto_load(has, || {
            if let Some(r) = sync_vars {
                self.read_autosave(env, r);
            }
        })
    }

    /// port: Rust.Ai.Gen2.CritterAnimal.ResetSyncVars
    pub fn reset_sync_vars(&mut self, env: &mut impl SyncBase) {
        env.base_reset_sync_vars();
        self.animal_name = None;
    }
}

/// port: Rust.Ai.Gen2.CritterAnimal.ShouldInvalidateCache
pub fn critter_should_invalidate_cache(env: &impl SyncBase, id: u8) -> bool {
    id == 0 || env.base_should_invalidate_cache(id)
}

impl FrogSync {
    /// port: Rust.Ai.Gen2.Frog.WriteSyncVar
    pub fn write_sync_var(&self, critter: &CritterSync, env: &mut impl SyncBase, id: u8, out: &mut Vec<u8>) -> bool {
        if id == 1 {
            syncvars::trace_write(env, "NavTarget");
            syncvars::write_vector3(out, self.nav_target);
            return true;
        }
        critter.write_sync_var(env, id, out)
    }

    /// port: Rust.Ai.Gen2.Frog.OnSyncVar
    pub fn on_sync_var(&mut self, critter: &mut CritterSync, env: &mut impl SyncBase, id: u8, r: &mut dyn SyncRead, from_auto_save: bool) -> bool {
        if id == 1 {
            let v = r.vector3();
            syncvars::read_into(env, "NavTarget", v, &mut self.nav_target);
            return true;
        }
        critter.on_sync_var(env, id, r, from_auto_save)
    }

    /// port: Rust.Ai.Gen2.Frog.AutoSaveSyncVars
    /// Frog's override writes nothing (`NavTarget` isn't autosaved, and it skips the base's).
    pub fn auto_save() -> bool {
        true
    }

    /// port: Rust.Ai.Gen2.Frog.AutoLoadSyncVars
    pub fn auto_load() -> bool {
        true
    }

    /// port: Rust.Ai.Gen2.Frog.ResetSyncVars
    pub fn reset_sync_vars(&mut self, critter: &mut CritterSync, env: &mut impl SyncBase) {
        critter.reset_sync_vars(env);
        self.nav_target = [0.0; 3];
    }
}

/// port: Rust.Ai.Gen2.Frog.ShouldInvalidateCache
pub fn frog_should_invalidate_cache(env: &impl SyncBase, id: u8) -> bool {
    id == 1 || critter_should_invalidate_cache(env, id)
}

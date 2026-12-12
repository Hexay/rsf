//! `LivestockAnimal`'s `[Sync(Autosave = true)]` properties: a setter that changes the value queues
//! the weaver id (`BaseEntity.QueueSyncVar`, the host's). Entity refs are net ids.

use super::Livestock;

/// `BaseEntity.QueueSyncVar`.
pub trait SyncQueue {
    fn queue_sync_var(&mut self, id: u8);
}

/// port: Rust.Ai.Gen2.LivestockAnimal.__GetWeaverID
pub fn weaver_id(property: &str) -> u8 {
    match property {
        "IsMale" => 0,
        "PregnantPartner" => 1,
        "AnimalName" => 2,
        "LeadingPlayer" => 3,
        "HomeTc" => 4,
        "Genes" => 5,
        "PregnantPartnerGenes" => 6,
        _ => u8::MAX,
    }
}

fn set<T: PartialEq>(field: &mut T, value: T, name: &str, q: &mut impl SyncQueue) {
    if *field != value {
        *field = value;
        q.queue_sync_var(weaver_id(name));
    }
}

impl Livestock {
    /// port: Rust.Ai.Gen2.LivestockAnimal.set_IsMale
    pub fn set_is_male(&mut self, q: &mut impl SyncQueue, v: bool) {
        set(&mut self.is_male, v, "IsMale", q);
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.set_PregnantPartner
    pub fn set_pregnant_partner(&mut self, q: &mut impl SyncQueue, v: Option<u64>) {
        set(&mut self.pregnant_partner, v, "PregnantPartner", q);
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.set_AnimalName
    pub fn set_animal_name(&mut self, q: &mut impl SyncQueue, v: Option<String>) {
        set(&mut self.animal_name, v, "AnimalName", q);
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.set_LeadingPlayer
    pub fn set_leading_player(&mut self, q: &mut impl SyncQueue, v: Option<u64>) {
        set(&mut self.leading_player, v, "LeadingPlayer", q);
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.set_HomeTc
    pub fn set_home_tc(&mut self, q: &mut impl SyncQueue, v: Option<u64>) {
        set(&mut self.home_tc, v, "HomeTc", q);
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.set_Genes
    pub fn set_genes(&mut self, q: &mut impl SyncQueue, v: i32) {
        set(&mut self.genes, v, "Genes", q);
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.set_PregnantPartnerGenes
    pub fn set_pregnant_partner_genes(&mut self, q: &mut impl SyncQueue, v: i32) {
        set(&mut self.pregnant_partner_genes, v, "PregnantPartnerGenes", q);
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.ResetSyncVars (the own fields; the base's are the host's).
    pub fn reset_sync_vars(&mut self) {
        self.is_male = false;
        self.pregnant_partner = None;
        self.animal_name = None;
        self.leading_player = None;
        self.home_tc = None;
        self.genes = 0;
        self.pregnant_partner_genes = 0;
    }
}

/// port: Rust.Ai.Gen2.LivestockAnimal.ShouldInvalidateCache — every own id; None = the base's.
pub fn should_invalidate_cache(id: u8) -> Option<bool> {
    (id <= 6).then_some(true)
}

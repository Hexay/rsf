//! Combat primitives: `HitInfo` (`hit`), damage types, damage to combat entities (`hurt`,
//! `structure`, `direction`), to players (`player`, `wounded`, `death`, `corpse`), armor
//! (`protection`), hit bones (`skeleton`) and the effects a hit plays (`effects`). The
//! `PlayerAttack` path is `melee`; the attack clock is `entity::attack`; gathering from what was
//! hit is `gather`. Design and the projectile hand-off: docs/server/COMBAT.md.

pub mod assist;
pub mod attacker_info;
pub mod commands;
pub mod convars;
pub mod corpse;
pub mod damage_type_port;
pub mod corpse_box;
pub mod corpse_loot;
pub mod data;
pub mod death;
pub mod death_marker;
pub mod map_markers;
pub mod pings;
pub mod direction;
pub mod drop_container;
pub mod drop_loot;
pub mod effects;
pub mod fall;
pub mod hit;
pub mod hit_info_port;
pub mod combat_log_port;
pub mod corpse_port;
pub mod effect_init_port;
pub mod hurt;
pub mod hurt_call;
pub mod health_port;
pub mod max_health;
pub mod metabolism;
pub mod npc_hits;
pub mod persistence;
pub mod pins;
pub mod player_corpse_port;
pub mod repair;
pub mod repair_construct;
pub mod construct_block;
pub mod repair_enabled;
pub mod repair_own;
pub mod player;
pub mod projectile;
pub mod protection;
pub mod respawn;
pub mod safe_zone;
pub mod safe_zone_loot;
pub mod skeleton;
pub mod shield_port;
pub mod state;
pub mod structure;
pub mod tick;
pub mod wound_recovery;
pub mod wounded;

use crate::truth::fields::DAMAGE_TYPES;

/// `Rust.DamageType` values used here.
pub mod damage {
    pub const GENERIC: usize = 0;
    pub const HUNGER: usize = 1;
    pub const THIRST: usize = 2;
    pub const POISON: usize = 7;
    pub const HEAT: usize = 5;
    pub const BLEEDING: usize = 6;
    pub const SUICIDE: usize = 8;
    pub const BULLET: usize = 9;
    pub const SLASH: usize = 10;
    pub const BLUNT: usize = 11;
    pub const FALL: usize = 12;
    pub const RADIATION: usize = 13;
    pub const BITE: usize = 14;
    pub const STAB: usize = 15;
    pub const EXPLOSION: usize = 16;
    pub const RADIATION_EXPOSURE: usize = 17;
    pub const DECAY: usize = 19;
    pub const ARROW: usize = 21;
    pub const ANTI_VEHICLE: usize = 22;
    pub const COLLISION: usize = 23;
    pub const FUN_WATER: usize = 24;
    pub const BEE_STING: usize = 25;
    pub const PAINTBALL: usize = 26;
}

/// `Rust.DamageTypeList`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DamageTypes(pub [f32; DAMAGE_TYPES]);

impl Default for DamageTypes {
    fn default() -> Self {
        Self([0.0; DAMAGE_TYPES])
    }
}

crate::by_value!(DamageTypes, Self::default(), { 0 => "types" });

#[crate::probe::methods]
impl DamageTypes {
    /// port: Rust.DamageTypeList.Add(List<DamageTypeEntry>)
    #[crate::probe::hit]
    pub fn add(&mut self, entries: &[(usize, f32)]) {
        for &(t, a) in entries {
            self.0[t] += a;
        }
    }

    /// port: Rust.DamageTypeList.Total — NaN and infinities are skipped.
    #[crate::probe::hit]
    pub fn total(&self) -> f32 {
        self.0.iter().filter(|a| a.is_finite()).sum()
    }

    pub fn get(&self, t: usize) -> f32 {
        self.0[t]
    }

    /// port: Rust.DamageTypeList.Has
    #[crate::probe::hit]
    pub fn has(&self, t: usize) -> bool {
        self.0[t] > 0.0
    }

    /// port: Rust.DamageTypeList.Scale
    #[crate::probe::hit]
    pub fn scale(&mut self, t: usize, f: f32) {
        self.0[t] *= f;
    }

    /// port: Rust.DamageTypeList.ScaleAll
    #[crate::probe::hit]
    pub fn scale_all(&mut self, f: f32) {
        for a in &mut self.0 {
            *a *= f;
        }
    }

    /// port: Rust.DamageTypeList.GetMajorityDamageType — ties go to the later type.
    #[crate::probe::hit]
    pub fn majority(&self) -> usize {
        let mut best = (0, 0.0);
        for (t, &a) in self.0.iter().enumerate() {
            if a.is_finite() && a >= best.1 {
                best = (t, a);
            }
        }
        best.0
    }

    /// port: Rust.DamageTypeList.IsMeleeType
    #[crate::probe::hit]
    pub fn is_melee_type(&self) -> bool {
        matches!(self.majority(), damage::BLUNT | damage::SLASH | damage::STAB)
    }

    /// port: Rust.DamageTypeList.IsBleedCausing
    #[crate::probe::hit]
    pub fn is_bleed_causing(&self) -> bool {
        matches!(
            self.majority(),
            damage::BITE | damage::SLASH | damage::STAB | damage::BULLET | damage::ARROW
        )
    }
}

/// port: Rust.DamageTypeEx.IsConsideredAnAttack
#[crate::probe::hit]
pub fn is_considered_an_attack(t: usize) -> bool {
    t != damage::DECAY && t != damage::COLLISION
}

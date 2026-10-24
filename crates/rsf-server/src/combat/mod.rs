//! Combat primitives: `HitInfo` (`hit`), damage types, damage to combat entities (`hurt`) and
//! the effects a hit plays (`effects`). The `PlayerAttack` path is `melee`; the attack clock is
//! `entity::attack`; gathering from what was hit is `gather`.

pub mod effects;
pub mod hit;
pub mod hurt;
pub mod projectile;

use crate::truth::fields::DAMAGE_TYPES;

/// `Rust.DamageType` values used here.
pub mod damage {
    pub const GENERIC: usize = 0;
    pub const BLEEDING: usize = 6;
    pub const BULLET: usize = 9;
    pub const SLASH: usize = 10;
    pub const BLUNT: usize = 11;
    pub const STAB: usize = 15;
    pub const EXPLOSION: usize = 16;
    pub const HEAT: usize = 5;
    pub const ARROW: usize = 21;
    pub const FUN_WATER: usize = 24;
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

impl DamageTypes {
    /// port: Rust.DamageTypeList.Add(List<DamageTypeEntry>)
    pub fn add(&mut self, entries: &[(usize, f32)]) {
        for &(t, a) in entries {
            self.0[t] += a;
        }
    }

    /// port: Rust.DamageTypeList.Total — NaN and infinities are skipped.
    pub fn total(&self) -> f32 {
        self.0.iter().filter(|a| a.is_finite()).sum()
    }

    pub fn get(&self, t: usize) -> f32 {
        self.0[t]
    }

    /// port: Rust.DamageTypeList.Has
    pub fn has(&self, t: usize) -> bool {
        self.0[t] > 0.0
    }

    /// port: Rust.DamageTypeList.GetMajorityDamageType — ties go to the later type.
    pub fn majority(&self) -> usize {
        let mut best = (0, 0.0);
        for (t, &a) in self.0.iter().enumerate() {
            if a.is_finite() && a >= best.1 {
                best = (t, a);
            }
        }
        best.0
    }
}

//! `Rust.DamageTypeEx` predicates not yet ported (Rust/DamageTypeEx.cs). Breadth pass: unwired.

use super::damage;

/// port: Rust.DamageTypeEx.IsBleedCausing
#[crate::probe::hit]
pub fn is_bleed_causing(t: usize) -> bool {
    matches!(t, damage::BITE | damage::SLASH | damage::STAB | damage::BULLET | damage::ARROW)
}

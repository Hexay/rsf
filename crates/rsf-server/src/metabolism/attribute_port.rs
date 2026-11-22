//! `MetabolismAttribute` members `metabolism::attribute::Attribute` lacks (MetabolismAttribute.cs).
//! Breadth pass: unwired.

use super::attribute::Attribute;
use crate::math::mathf::clamp;
use crate::rand::Draw;

/// port: MetabolismAttribute.get_EffectiveMax
#[crate::probe::hit]
pub fn effective_max(a: &Attribute) -> f32 {
    a.max + a.bonus_max
}

/// port: MetabolismAttribute.InverseFraction
#[crate::probe::hit]
pub fn inverse_fraction(a: &Attribute) -> f32 {
    1.0 - a.fraction()
}

/// port: MetabolismAttribute.Set — clamped to `[min, EffectiveMax]`.
#[crate::probe::hit]
pub fn set(a: &mut Attribute, val: f32) {
    a.value = clamp(val, a.min, effective_max(a));
}

/// port: MetabolismAttribute.SetValue — unclamped.
#[crate::probe::hit]
pub fn set_value(a: &mut Attribute, new_value: f32) {
    a.value = new_value;
}

/// port: MetabolismAttribute.Reset — `Random.Range(startMin, startMax)` clamped to `[min, max]`.
#[crate::probe::hit]
pub fn reset_rolled(a: &mut Attribute, rng: &mut impl Draw) {
    a.bonus_max = 0.0;
    a.value = clamp(rng.range(a.start_min, a.start_max), a.min, a.max);
}

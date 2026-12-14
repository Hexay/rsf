//! `MetabolismAttribute`: one bounded value plus the last-sent tracking `SendChanges` reads.

use crate::math::cast::MonoClamp;
use crate::math::mathf::{inverse_lerp, move_towards};

/// `MetabolismAttribute.Type`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Calories,
    Hydration,
    Heartrate,
    Poison,
    Radiation,
    Bleeding,
    Health,
    HealthOverTime,
}

impl Kind {
    /// The enum name as items.json writes it.
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "Calories" => Self::Calories,
            "Hydration" => Self::Hydration,
            "Heartrate" => Self::Heartrate,
            "Poison" => Self::Poison,
            "Radiation" => Self::Radiation,
            "Bleeding" => Self::Bleeding,
            "Health" => Self::Health,
            "HealthOverTime" => Self::HealthOverTime,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Attribute {
    pub start_min: f32,
    pub start_max: f32,
    pub min: f32,
    pub max: f32,
    pub value: f32,
    pub bonus_max: f32,
    pub last_value: f32,
    pub last_great_fraction: f32,
}

crate::by_value!(Attribute, Self::new(0.0, 0.0, 0.0, 0.0), {
    start_min => "startMin", start_max => "startMax", min => "min", max => "max", value => "value",
    bonus_max => "bonusMax", last_value => "lastValue", last_great_fraction => "lastGreatFraction",
});

#[crate::probe::methods]
impl Attribute {
    pub const fn new(min: f32, max: f32, start_min: f32, start_max: f32) -> Self {
        Self {
            start_min,
            start_max,
            min,
            max,
            value: 0.0,
            bonus_max: 0.0,
            last_value: 0.0,
            last_great_fraction: 0.0,
        }
    }

    pub fn effective_max(&self) -> f32 {
        self.max + self.bonus_max
    }

    /// port: MetabolismAttribute.Reset — the start range's midpoint; `metabolism::reset` rolls
    /// vanilla's `Random.Range` over it.
    #[crate::probe::hit]
    pub fn reset(&mut self) {
        self.bonus_max = 0.0;
        self.value = ((self.start_min + self.start_max) * 0.5).mono_clamp(self.min, self.max);
    }

    /// port: MetabolismAttribute.Fraction
    #[crate::probe::hit]
    pub fn fraction(&self) -> f32 {
        inverse_lerp(self.min, self.max, self.value)
    }

    /// port: MetabolismAttribute.OverfillFraction
    #[crate::probe::hit]
    pub fn overfill_fraction(&self) -> f32 {
        if self.max <= 0.0 {
            return 0.0;
        }
        ((self.value - self.max) / self.max).mono_clamp(0.0, 1.0)
    }

    fn clamped(&self, v: f32) -> f32 {
        v.mono_clamp(self.min, self.effective_max())
    }

    /// port: MetabolismAttribute.Add
    #[crate::probe::hit]
    pub fn add(&mut self, v: f32) {
        self.value = self.clamped(self.value + v);
    }

    /// port: MetabolismAttribute.Subtract
    #[crate::probe::hit]
    pub fn subtract(&mut self, v: f32) {
        self.value = self.clamped(self.value - v);
    }

    /// port: MetabolismAttribute.Increase
    #[crate::probe::hit]
    pub fn increase(&mut self, target: f32) {
        let target = self.clamped(target);
        if target > self.value {
            self.value = target;
        }
    }

    /// port: MetabolismAttribute.MoveTowards
    #[crate::probe::port(ent = None, user = None)]
    pub fn move_towards(&mut self, f_target: f32, f_rate: f32) {
        if f_rate != 0.0 {
            self.value = self.clamped(move_towards(self.value, f_target, f_rate));
        }
    }

    /// port: MetabolismAttribute.HasChanged — moved more than 0.01 since the last send.
    #[crate::probe::hit]
    pub fn has_changed(&mut self) -> bool {
        let changed = (self.last_value - self.value).abs() > 0.01;
        if changed {
            self.last_value = self.value;
        }
        changed
    }

    /// port: MetabolismAttribute.get_greatFraction
    #[crate::probe::hit]
    pub fn great_fraction(&self) -> f32 {
        (self.fraction() / 0.1).floor() / 10.0
    }

    /// port: MetabolismAttribute.HasGreatlyChanged — a new tenth of the range, or reaching a
    /// bound.
    #[crate::probe::hit]
    pub fn has_greatly_changed(&mut self) -> bool {
        let f = self.great_fraction();
        let at_bound = self.value == self.min || self.value == self.effective_max();
        let result = self.last_great_fraction != f || (at_bound && self.value != self.last_value);
        self.last_great_fraction = f;
        self.last_value = self.value;
        result
    }
}

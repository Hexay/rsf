//! `ResourceDispenser`: what a tree or ore node still holds and how much one hit takes out.
//! Arithmetic follows Mono's managed float rule — each expression evaluated wide and narrowed
//! to f32 where C# stores it (a local, a field, a float argument).

use bevy_ecs::prelude::Component;

use crate::rand::Draw;
use crate::truth::ItemDefinitions;
use crate::truth::components::{DispenserInfo, GatherType};

/// `ItemAmount`: `amount` left of the prefab's `startAmount`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ItemAmount {
    pub itemid: i32,
    pub amount: f32,
    pub start: f32,
}

#[derive(Component, Debug, Clone, PartialEq)]
pub struct Dispenser {
    pub gather_type: GatherType,
    pub contained: Vec<ItemAmount>,
    pub finish_bonus: Vec<ItemAmount>,
    pub max_destroy_fraction_for_finish_bonus: f32,
    pub force_full_finish_bonus: bool,
    pub fraction_remaining: f32,
    pub categories_remaining: i32,
    pub starting_item_counts: f32,
}

/// `(float)(a op b)` evaluated wide.
fn narrow(x: f64) -> f32 {
    x as f32
}

impl Dispenser {
    /// port: ResourceDispenser.Initialize — `UpdateFraction`, `UpdateRemainingCategories`,
    /// `CountAllItems`; items unknown to `defs` are dropped.
    #[crate::probe::hit]
    pub fn new(info: &DispenserInfo, defs: &ItemDefinitions) -> Option<Self> {
        let amounts = |list: &[(String, f32)]| -> Vec<ItemAmount> {
            list.iter()
                .filter_map(|(name, a)| {
                    Some(ItemAmount {
                        itemid: defs.by_name(name)?.itemid,
                        amount: *a,
                        start: *a,
                    })
                })
                .collect()
        };
        let mut d = Self {
            gather_type: info.gather_type?,
            contained: amounts(&info.contained),
            finish_bonus: amounts(&info.finish_bonus),
            max_destroy_fraction_for_finish_bonus: info.max_destroy_fraction_for_finish_bonus,
            force_full_finish_bonus: info.force_full_finish_bonus,
            fraction_remaining: 1.0,
            categories_remaining: 0,
            starting_item_counts: 0.0,
        };
        d.update_vars();
        d.starting_item_counts = d
            .contained
            .iter()
            .fold(0.0, |s, i| narrow(f64::from(s) + f64::from(i.start)));
        Some(d)
    }

    /// port: ResourceDispenser.UpdateFraction + UpdateRemainingCategories
    #[crate::probe::hit]
    pub fn update_vars(&mut self) {
        let (mut start, mut left) = (0.0f32, 0.0f32);
        for i in &self.contained {
            start = narrow(f64::from(start) + f64::from(i.start));
            left = narrow(f64::from(left) + f64::from(i.amount));
        }
        self.fraction_remaining = if start == 0.0 {
            0.0
        } else {
            narrow(f64::from(left) / f64::from(start))
        };
        self.categories_remaining = self.contained.iter().filter(|i| i.amount > 0.0).count() as i32;
    }

    /// port: ResourceDispenser.GiveResources — a random start index, the first item with
    /// something left; `(itemid, amount to give)` or `None` when nothing is given. `pinned`:
    /// the recording's gives for this hit, which decide the `f < 1` coin (`pins::pinned_win`).
    #[allow(clippy::too_many_arguments)]
    #[crate::probe::hit]
    pub fn give_resources(
        &mut self,
        rng: &mut impl Draw,
        pinned: Option<&[(i32, i32)]>,
        gather_damage: f32,
        destroy_fraction: f32,
        health: f32,
        max_health: f32,
    ) -> Option<(i32, i32)> {
        if gather_damage <= 0.0 {
            return None;
        }
        let pick = self.pick(rng, pinned)?;
        self.give_picked(pick, rng, pinned, Some((gather_damage, destroy_fraction)), health, max_health)
    }

    /// GiveResources' pick: from a random start index, the first item with something left.
    /// `pinned`: the recording's gives decide the index (the draw is still taken); an item
    /// they don't name falls back to the draw.
    pub fn pick(&self, rng: &mut impl Draw, pinned: Option<&[(i32, i32)]>) -> Option<usize> {
        let count = self.contained.len();
        let start = rng.range_int(0, count as i32) as usize;
        let order = || (0..count).map(|k| (start + k) % count).filter(|&i| self.contained[i].amount > 0.0);
        let named = |i: &usize| pinned.is_some_and(|g| g.iter().any(|&(id, _)| id == self.contained[*i].itemid));
        order().find(named).or_else(|| order().next())
    }

    /// GiveResources' tail: GiveResourceFromItem on item `pick` with (gatherDamage,
    /// destroyFraction) — `None`: a plugin skipped it — then UpdateVars.
    pub fn give_picked(
        &mut self,
        pick: usize,
        rng: &mut impl Draw,
        pinned: Option<&[(i32, i32)]>,
        gather: Option<(f32, f32)>,
        health: f32,
        max_health: f32,
    ) -> Option<(i32, i32)> {
        let starting = self.starting_item_counts;
        let coin = super::pins::pinned_win(pinned, self.contained[pick].itemid, 1);
        let given = gather.and_then(|(gather_damage, destroy_fraction)| {
            give_from_item(&mut self.contained[pick], rng, coin, starting, gather_damage, destroy_fraction, health, max_health)
        });
        self.update_vars();
        given.map(|n| (self.contained[pick].itemid, n))
    }

    /// port: ResourceDispenser.AssignFinishBonus (amounts) — `ceil((int)amount × clamp01(f))` of
    /// each bonus item; the caller adds the yield bonus (`yield_bonus`); no softcore rate.
    #[crate::probe::hit]
    pub fn finish_bonus(&self, fraction: f32) -> Vec<(i32, i32)> {
        let fraction = if self.force_full_finish_bonus {
            1.0
        } else {
            fraction
        };
        if fraction <= 0.0 {
            return Vec::new();
        }
        self.finish_bonus
            .iter()
            .map(|b| {
                let n = narrow(f64::from(b.amount as i32) * f64::from(fraction.clamp(0.0, 1.0)));
                (b.itemid, n.ceil() as i32)
            })
            .collect()
    }
}

/// port: ResourceDispenser.GiveResourceFromItem — the amount given before the yield bonus (the
/// caller's, `yield_bonus`; no softcore gather rate), or `None`. `coin`: the pinned outcome of
/// the `f < 1` roll.
#[allow(clippy::too_many_arguments)]
#[crate::probe::hit]
fn give_from_item(
    item: &mut ItemAmount,
    rng: &mut impl Draw,
    coin: Option<bool>,
    starting_item_counts: f32,
    gather_damage: f32,
    destroy_fraction: f32,
    health: f32,
    max_health: f32,
) -> Option<i32> {
    if item.amount == 0.0 {
        return None;
    }
    let hp = narrow(f64::from(gather_damage.min(health)) / f64::from(max_health));
    let share = narrow(f64::from(item.start) / f64::from(starting_item_counts));
    let mut f =
        narrow(f64::from(item.start) * f64::from(hp) / f64::from(share)).clamp(0.0, item.amount);
    f = f64::from(f).round_ties_even() as f32;
    let mut waste = narrow(f64::from(f) * f64::from(destroy_fraction) * 2.0);
    if f64::from(item.amount) <= f64::from(f) + f64::from(waste) {
        let scale = narrow((f64::from(f) + f64::from(waste)) / f64::from(item.amount));
        f = narrow(f64::from(f) / f64::from(scale));
        waste = narrow(f64::from(waste) / f64::from(scale));
    }
    item.amount = narrow(f64::from(item.amount) - f64::from(f.floor()));
    item.amount = narrow(f64::from(item.amount) - f64::from(waste.floor()));
    if f < 1.0 {
        let win = coin.unwrap_or_else(|| rng.range(0.0, 1.0) <= f);
        f = if win { 1.0 } else { 0.0 };
        item.amount = 0.0;
    }
    if item.amount < 0.0 {
        item.amount = 0.0;
    }
    (f >= 1.0).then(|| f.floor() as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pinned_gives_choose_the_item() {
        let item = |itemid| ItemAmount { itemid, amount: 10.0, start: 10.0 };
        let d = Dispenser {
            gather_type: GatherType::Flesh,
            contained: vec![item(1), item(2), item(3)],
            finish_bonus: Vec::new(),
            max_destroy_fraction_for_finish_bonus: 0.2,
            force_full_finish_bonus: false,
            fraction_remaining: 1.0,
            categories_remaining: 3,
            starting_item_counts: 30.0,
        };
        let mut rng = crate::sim::SimRng::default();
        for want in 0..3 {
            assert_eq!(d.pick(&mut rng, Some(&[(want as i32 + 1, 13)])), Some(want));
        }
        assert!(d.pick(&mut rng, Some(&[(9, 1)])).is_some());
    }
}

//! `MiningQuarry.FuelCheck` / `ProcessResources`: diesel buys `workPerFuel`, each tick spends
//! `workToAdd` of it on every extractable entry, whole `workNeeded`s become hopper items.

use super::Deposit;
use crate::env::{Env, traced};

/// The prefab's `MiningQuarry` / `BaseResourceExtractor` fields a tick reads.
#[derive(Debug, Clone, Copy)]
pub struct QuarryDef {
    pub work_to_add: f32,
    pub work_per_fuel: f32,
    pub can_extract_liquid: bool,
    pub can_extract_solid: bool,
}

/// What a tick asks of the quarry's children and the engine.
pub trait QuarryEnv: Env {
    /// The fuel storage's `FindItemByItemName("diesel_barrel")` with `amount >= 1`, `UseItem()`d.
    fn use_diesel(&mut self) -> bool;
    /// `ItemManager.Create(itemid, amount)` → `MoveToContainer(hopper)`; false = refused (the item removed).
    fn to_hopper(&mut self, itemid: i32, amount: i32) -> bool;
    /// `SetOn(isOn)`: `On` on quarry and switch, the `ProcessResources` repeat (re)started or cancelled.
    fn set_on(&mut self, on: bool);
    /// `GameModeSoftcore.gather_rate` when the active mode is softcore.
    fn softcore_gather_rate(&self) -> Option<f32> {
        None
    }
}

/// port: MiningQuarry.FuelCheck
pub fn fuel_check(env: &mut dyn QuarryEnv, ent: u64, def: &QuarryDef, pending_work: &mut f32) -> bool {
    traced(env, "MiningQuarry.FuelCheck", ent, &[], |env| {
        if *pending_work > 0.0 {
            return true;
        }
        if !env.use_diesel() {
            return false;
        }
        *pending_work += def.work_per_fuel;
        true
    })
}

/// port: MiningQuarry.ProcessResources (`deposit` None: no linked deposit or no hopper → nothing).
pub fn process_resources(env: &mut dyn QuarryEnv, ent: u64, def: &QuarryDef, pending_work: &mut f32, deposit: Option<&mut Deposit>) {
    traced(env, "MiningQuarry.ProcessResources", ent, &[], |env| tick(env, ent, def, pending_work, deposit));
}

fn tick(env: &mut dyn QuarryEnv, ent: u64, def: &QuarryDef, pending_work: &mut f32, deposit: Option<&mut Deposit>) {
    let Some(deposit) = deposit else { return };
    if !fuel_check(env, ent, def, pending_work) {
        env.set_on(false);
    }
    let work = def.work_to_add.min(*pending_work);
    *pending_work -= work;
    for r in &mut deposit.entries {
        if (!def.can_extract_liquid && r.liquid) || (!def.can_extract_solid && !r.liquid) {
            continue;
        }
        let before = (r.work_done / r.work_needed).floor() as i32;
        r.work_done += work;
        let after = (r.work_done / r.work_needed).floor() as i32;
        if r.work_done > r.work_needed {
            r.work_done %= r.work_needed;
        }
        if before == after {
            continue;
        }
        let mut n = after - before;
        if let Some(rate) = env.softcore_gather_rate() {
            n = 1.max(round_to_int(n as f32 * rate));
        }
        if !env.to_hopper(r.itemid, n) {
            env.set_on(false);
        }
    }
}

/// `Mathf.RoundToInt`: banker's rounding (`Math.Round`).
fn round_to_int(x: f32) -> i32 {
    x.round_ties_even() as i32
}

#[cfg(test)]
mod tests {
    use super::super::Entry;
    use super::*;

    #[derive(Default)]
    struct T {
        made: Vec<(i32, i32)>,
        diesel: i32,
        on: Vec<bool>,
    }

    impl Env for T {
        fn can_build(&mut self, _: u64) -> bool {
            false
        }
    }

    impl QuarryEnv for T {
        fn use_diesel(&mut self) -> bool {
            self.diesel -= 1;
            self.diesel >= 0
        }
        fn to_hopper(&mut self, itemid: i32, amount: i32) -> bool {
            self.made.push((itemid, amount));
            true
        }
        fn set_on(&mut self, on: bool) {
            self.on.push(on);
        }
    }

    fn e(itemid: i32, work_needed: f32, liquid: bool) -> Entry {
        Entry { itemid, efficiency: 1.0, amount: 1000, start_amount: 1000, work_needed, work_done: 0.0, spawn_type: 0, liquid }
    }

    #[test]
    fn hqm_quarry_makes_two_per_tick_and_keeps_the_remainder() {
        let def = QuarryDef { work_to_add: 40.0, work_per_fuel: 1000.0, can_extract_liquid: false, can_extract_solid: true };
        let mut d = Deposit { entries: vec![e(1, 20.0, false), e(2, 16.666666, true), e(3, 7.5, false)], ..Deposit::default() };
        let (mut t, mut pending) = (T { diesel: 1, ..T::default() }, 0.0);
        process_resources(&mut t, 1, &def, &mut pending, Some(&mut d));
        assert_eq!(t.made, vec![(1, 2), (3, 5)]);
        assert_eq!((pending, d.entries[0].work_done, d.entries[1].work_done, d.entries[2].work_done), (960.0, 0.0, 0.0, 2.5));
    }
}

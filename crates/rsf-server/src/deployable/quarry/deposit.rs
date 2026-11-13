//! `ResourceDepositManager.ResourceDeposit` as a quarry reads it: the entries' work counters.

use crate::truth::ItemDefinitions;

/// `ResourceDepositEntry` (`amount`/`efficiency` are never read by a quarry).
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub itemid: i32,
    pub work_needed: f32,
    pub work_done: f32,
    pub liquid: bool,
}

/// port: MiningQuarry.UpdateStaticDeposit — the fixed table of a `QuarryType`, then the liquids.
#[crate::probe::hit]
pub fn static_deposit(defs: &ItemDefinitions, static_type: i32) -> Vec<Entry> {
    let solids: &[(&str, f32)] = match static_type {
        0 => &[("stones", 0.3), ("metal.ore", 5.0), ("sulfur.ore", 7.5), ("hq.metal.ore", 75.0)],
        1 => &[("metal.ore", 1.0), ("stones", 0.2)],
        2 => &[("sulfur.ore", 1.0)],
        3 => &[("hq.metal.ore", 20.0)],
        _ => &[],
    };
    let liquids: [(&str, f32); 2] = [("crude.oil", 16.666666), ("lowgradefuel", 5.882353)];
    let entry = |(name, work_needed): (&str, f32), liquid| Some(Entry { itemid: defs.by_name(name)?.itemid, work_needed, work_done: 0.0, liquid });
    solids.iter().filter_map(|&s| entry(s, false)).chain(liquids.into_iter().filter_map(|l| entry(l, true))).collect()
}

/// port: MiningQuarry.ProcessResources' deposit loop — `work` onto each extractable entry;
/// returns the entries and the `(itemid, count)` each whole `workNeeded` crossed made, in order.
#[crate::probe::hit]
pub fn add_work(mut entries: Vec<Entry>, work: f32, liquid: bool, solid: bool) -> (Vec<Entry>, Vec<(i32, i32)>) {
    let mut made = Vec::new();
    for r in entries.iter_mut().filter(|r| if r.liquid { liquid } else { solid }) {
        let before = (r.work_done / r.work_needed).floor() as i32;
        r.work_done += work;
        let after = (r.work_done / r.work_needed).floor() as i32;
        if r.work_done > r.work_needed {
            r.work_done %= r.work_needed;
        }
        if before != after {
            made.push((r.itemid, after - before));
        }
    }
    (entries, made)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(work_needed: f32, liquid: bool) -> Entry {
        Entry { itemid: 1, work_needed, work_done: 0.0, liquid }
    }

    #[test]
    fn hqm_quarry_makes_two_per_tick_and_keeps_the_remainder() {
        let (es, made) = add_work(vec![e(20.0, false), e(16.666666, true)], 40.0, false, true);
        assert_eq!(made, vec![(1, 2)]);
        assert_eq!(es[0].work_done, 0.0);
        assert_eq!(es[1].work_done, 0.0);
        let (es, made) = add_work(vec![e(7.5, false)], 40.0, false, true);
        assert_eq!(made, vec![(1, 5)]);
        assert_eq!(es[0].work_done, 2.5);
    }
}

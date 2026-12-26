//! What an installed workbench upgrade does for the player at the bench.

use bevy_ecs::prelude::*;

use super::benches_upgrades::{ACCELERATED, COMFORT, RANGE, SALVAGE, lab_at, move_in, take_out};
use super::blueprints::{BENCH, Lab, SCRAP};
use super::craft_fixture::{HATCHET, WOOD, add};
use crate::base::flags::{ON, set_local};
use crate::craft::workbench::{cached_bench, current_craft_level};
use crate::metabolism::environment::{ComfortTrigger, current_comfort};

/// The durations `note.craft_start` announces for a batch of five hatchets (1 s each, half a tier above).
fn batch(l: &mut Lab) -> Vec<f32> {
    l.c.give(WOOD, 100, 0);
    crate::blueprints::player::unlock(l.c.h.sim.world_mut(), l.player, HATCHET);
    l.c.console(&add(HATCHET, 5));
    let starts = |s: String| s.strip_prefix("note.craft_start ")?.split('"').nth(3)?.parse().ok();
    l.c.run_lines(5.0).into_iter().filter_map(starts).collect()
}

#[test]
fn each_further_piece_of_a_batch_is_faster_at_an_accelerated_bench() {
    let (mut l, b) = lab_at(Lab::bench);
    assert_eq!(batch(&mut l), [0.5; 5]);
    move_in(&mut l, b, ACCELERATED, 2);
    assert_eq!(batch(&mut l), [0.5, 0.375, 0.25, 0.125, 0.125]);
}

#[test]
fn a_salvage_upgrade_lowers_the_tech_trees_prices() {
    for (upgraded, left) in [(false, 500 - 15 - 30 - 60), (true, 500 - 12 - 24 - 48)] {
        let (mut l, b) = lab_at(Lab::bench);
        l.c.give(SCRAP, 500, 0);
        if upgraded {
            move_in(&mut l, b, SALVAGE, 2);
        }
        l.unlock(b, 4, 0, false);
        assert_eq!(l.c.amount(SCRAP), left, "upgraded {upgraded}");
    }
}

fn level(l: &mut Lab) -> f32 {
    l.c.run(0.6);
    current_craft_level(l.c.h.sim.world_mut(), l.player)
}

#[test]
fn a_range_upgrade_lets_the_player_craft_from_further_away() {
    let (mut l, b) = lab_at(|l| l.bench_behind(3.0));
    assert_eq!(level(&mut l), 0.0);
    move_in(&mut l, b, RANGE, 2);
    assert_eq!(level(&mut l), 1.0);
    take_out(&mut l, b, 2);
    assert_eq!(level(&mut l), 0.0);
}

#[test]
fn of_two_benches_of_a_level_the_one_with_more_upgrades_counts() {
    let (mut l, first) = lab_at(Lab::bench);
    let second = l.spawn(BENCH, -1.2);
    let open = |l: &mut Lab, bench| _ = l.call(bench, "Workbench.RPC_OpenUpgradeInventory", Vec::new());
    for upgraded in [second, first] {
        open(&mut l, upgraded);
        move_in(&mut l, upgraded, ACCELERATED, 2);
        // an opened panel reorders the triggers: either bench comes first once
        for opened in [first, second] {
            open(&mut l, opened);
            assert_eq!(level(&mut l), 1.0);
            assert_eq!(cached_bench(l.c.h.sim.world(), l.player), Some(upgraded));
        }
        open(&mut l, upgraded);
        take_out(&mut l, upgraded, 2);
    }
}

fn comfort(l: &mut Lab) -> f32 {
    current_comfort(l.c.h.sim.world_mut(), l.player)
}

fn working(l: &mut Lab, bench: Entity, on: bool) {
    set_local(l.c.h.sim.world_mut(), bench, ON, on);
}

#[test]
fn a_comfort_upgrade_comforts_the_players_around_the_bench() {
    let (mut l, b) = lab_at(Lab::bench);
    working(&mut l, b, true);
    assert_eq!(comfort(&mut l), 0.0, "none of its own");
    move_in(&mut l, b, COMFORT, 2);
    assert_eq!(comfort(&mut l), 1.0);
    working(&mut l, b, false);
    assert_eq!(comfort(&mut l), 1.0, "whether the bench works or not");
    take_out(&mut l, b, 2);
    assert_eq!(comfort(&mut l), 0.0);
}

#[test]
fn a_range_upgrade_widens_the_comfort_trigger_too() {
    let (mut l, b) = lab_at(Lab::bench);
    move_in(&mut l, b, COMFORT, 2);
    // the size, not the comfort: CalculateComfort falls to 0 within 1 m past minComfortRange at any size
    let size = |l: &Lab| l.c.h.sim.world().get::<ComfortTrigger>(b).map(|t| t.trigger_size);
    assert_eq!(size(&l), Some(4.0));
    move_in(&mut l, b, RANGE, 3);
    assert_eq!(size(&l), Some(4.0 * (2.0 * 0.95)));
    take_out(&mut l, b, 3);
    assert_eq!(size(&l), Some(4.0));
}

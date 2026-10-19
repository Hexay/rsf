//! Crafting on the harness: `craft.add` → `note.craft_add` / `note.craft_start` /
//! `note.craft_done` / `note.inv` on vanilla's timeline (out/corpus/2026-10-19-vanilla-gather-
//! realclient: building plan 20 wood 15 s, bandage 4 cloth 5 s), the queue, cancel and refunds,
//! ingredient checks. Fixture: `craft_fixture`; workbench levels: `craft_bench`.

use super::craft_fixture::*;
use crate::item::moves::{BELT, MAIN};

#[test]
fn a_building_plan_takes_20_wood_and_arrives_15_s_after_it_starts_like_vanilla() {
    let mut c = crafter();
    c.give(WOOD, 100, MAIN);
    let out = c.console(&add(PLANNER, 1));
    assert_eq!(lines(&out), [r#"note.craft_add "1" "1525520776" "1" "0""#]);
    assert_eq!(c.amount(WOOD), 80);
    let log = c.run(16.0);
    let at = |line: &str| log.iter().find(|(_, l)| l == line).map(|(t, _)| *t);
    let start = at(r#"note.craft_start "1" "15" "1""#).expect("craft_start");
    let done = at(r#"note.craft_done "1" "1" "0""#).expect("craft_done");
    assert_eq!(
        log.iter().filter(|(_, l)| l.contains("craft_done")).count(),
        1
    );
    assert!((15.0..15.15).contains(&(done - start)), "{}", done - start);
    assert_eq!(at(r#"note.inv "1525520776" "1""#), Some(done), "{log:?}");
    assert_eq!(
        c.stacks(BELT, PLANNER),
        [1],
        "GetIdealPickupContainer: usable → belt"
    );
}

#[test]
fn queued_tasks_run_one_after_another_and_multiples_restart_per_item() {
    let mut c = crafter();
    c.give(CLOTH, 20, MAIN);
    c.console(&add_exact(BANDAGE, 2));
    c.console(&add(BANDAGE, 1));
    assert_eq!(c.amount(CLOTH), 8);
    let log = c.run_lines(16.0);
    let crafting: Vec<&String> = log.iter().filter(|l| l.contains("craft_")).collect();
    assert_eq!(
        crafting,
        [
            r#"note.craft_start "1" "5" "2""#,
            r#"note.craft_done "1" "1" "1""#,
            r#"note.craft_start "1" "5" "1""#,
            r#"note.craft_done "1" "1" "0""#,
            r#"note.craft_start "2" "5" "1""#,
            r#"note.craft_done "2" "1" "0""#,
        ]
    );
    assert_eq!(c.amount(BANDAGE), 3);
    assert_eq!(c.amount(CLOTH), 8);
}

#[test]
fn cancelling_refunds_what_is_left_of_the_task_into_main() {
    let mut c = crafter();
    c.give(CLOTH, 20, BELT);
    c.console(&add_exact(BANDAGE, 3));
    assert_eq!(c.amount(CLOTH), 8);
    c.run(5.3);
    assert_eq!(c.amount(BANDAGE), 1);
    let out = c.console(r#"craft.canceltask "1""#);
    assert_eq!(lines(&out), [r#"note.craft_done "1" "0""#]);
    assert_eq!(
        c.stacks(MAIN, CLOTH),
        [8],
        "two bandages' cloth back, into main"
    );
    assert_eq!(c.stacks(BELT, CLOTH), [8]);
    // The cancelled head leaves the queue on the next ServerUpdate, with a second done note.
    assert_eq!(c.run_lines(0.3), [r#"note.craft_done "1" "0""#]);
    let out = c.console(r#"craft.canceltask "1""#);
    assert_eq!(replies(&out), ["Couldn't cancel task!"]);
}

#[test]
fn craft_cancel_by_item_cancels_the_first_live_task_for_it() {
    let mut c = crafter();
    c.give(WOOD, 100, MAIN);
    c.console(&add(PLANNER, 1));
    c.console(&add(PLANNER, 1));
    assert_eq!(c.amount(WOOD), 60);
    let out = c.console(&format!(r#"craft.cancel "{PLANNER}""#));
    assert_eq!(lines(&out), [r#"note.craft_done "1" "0""#]);
    let out = c.console(&format!(r#"craft.cancel "{PLANNER}""#));
    assert_eq!(lines(&out), [r#"note.craft_done "2" "0""#]);
    assert_eq!(
        c.stacks(MAIN, WOOD),
        [100],
        "refunds merge back into the stack"
    );
}

#[test]
fn ingredients_come_from_main_then_belt_and_shortfalls_are_refused() {
    let mut c = crafter();
    c.give(WOOD, 15, MAIN);
    c.give(WOOD, 10, BELT);
    let out = c.console(&add_exact(PLANNER, 2));
    assert_eq!(replies(&out), ["Couldn't craft!"]);
    assert!(lines(&out).is_empty());
    let out = c.console(&add(PLANNER, 1));
    assert!(replies(&out).is_empty());
    assert!(c.stacks(MAIN, WOOD).is_empty());
    assert_eq!(c.stacks(BELT, WOOD), [5]);
}

#[test]
fn the_fallback_flag_crafts_as_many_as_the_ingredients_allow() {
    let mut c = crafter();
    c.give(CLOTH, 9, MAIN);
    let out = c.console(&add(BANDAGE, 3));
    let want = format!(r#"note.craft_add "1" "{BANDAGE}" "2" "0""#);
    assert_eq!(lines(&out), [want]);
    assert_eq!(c.amount(CLOTH), 1);
}

#[test]
fn unknown_unlearned_and_overfull_requests_get_vanilla_replies() {
    let mut c = crafter();
    c.give(WOOD, 1000, MAIN);
    assert_eq!(replies(&c.console(&add(12345, 1))), ["Item not found"]);
    assert_eq!(replies(&c.console(&add(WOOD, 1))), ["Blueprint not found"]);
    let out = c.console(&add(PICKAXE, 1));
    assert_eq!(replies(&out), ["You can't craft this item"]);
    // Planners stack 1 (craftingStackable 10): eight tasks of 10 fill the queue.
    for _ in 0..4 {
        assert!(replies(&c.console(&add_exact(PLANNER, 10))).is_empty());
    }
    c.give(WOOD, 1000, MAIN);
    for _ in 0..4 {
        assert!(replies(&c.console(&add_exact(PLANNER, 10))).is_empty());
    }
    let out = c.console(&add(PLANNER, 1));
    assert_eq!(
        replies(&out),
        ["Couldn't craft!"],
        "more than 8 stacks queued"
    );
}

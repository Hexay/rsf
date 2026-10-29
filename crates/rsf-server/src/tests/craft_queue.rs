//! The craft queue across a rejoin (`ItemCrafter.SendToOwner` in PlayerInit) and a death
//! (`CancelAll` in OnDied).

use std::time::Duration;

use rsf_net::Packet;

use super::craft_fixture::{PLANNER, WOOD, add, crafter, lines};
use super::harness::{A_ID, packets};
use crate::entity::{NetId, NetIndex};
use crate::item::moves::MAIN;

fn queued_two() -> super::craft_fixture::Crafter {
    let mut c = crafter();
    c.give(WOOD, 40, MAIN);
    c.console(&add(PLANNER, 1));
    c.console(&add(PLANNER, 1));
    c
}

#[test]
fn a_rejoining_player_hears_its_queue_again() {
    let mut c = queued_two();
    c.h.disconnect(1);
    c.h.advance(Duration::from_millis(100));
    let out = c.h.join(2, 7);
    let adds: Vec<String> = packets(&out, 2)
        .into_iter()
        .filter_map(|p| match p {
            Packet::ConsoleCommandS2C(l) if l.0.starts_with("note.craft_add") => Some(l.0),
            _ => None,
        })
        .collect();
    assert_eq!(
        adds,
        [
            format!(r#"note.craft_add "1" "{PLANNER}" "1" "0""#),
            format!(r#"note.craft_add "2" "{PLANNER}" "1" "0""#),
        ]
    );
}

#[test]
fn death_cancels_every_task_before_the_corpse_takes_the_refunds() {
    let mut c = queued_two();
    c.run(0.2);
    let w = c.h.sim.world_mut();
    let p = w.resource::<NetIndex>().0[&NetId(A_ID)];
    crate::combat::wounded::die(w, p, None);
    let out = c.h.advance(Duration::from_millis(50));
    let l = lines(&out);
    let done: Vec<&String> = l.iter().filter(|l| l.starts_with("note.craft_done")).collect();
    assert_eq!(done, [r#"note.craft_done "1" "0""#, r#"note.craft_done "2" "0""#], "{l:?}");
    assert_eq!(c.amount(WOOD), 0, "the refunds went into the corpse with the rest");
}

#[test]
fn a_death_line_names_the_initiators_category() {
    use crate::combat::death::category;
    let chain = |c: &[&str]| c.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    assert_eq!(category(&chain(&["PolarBear", "Bear", "BaseNPC2"])), "Polarbear");
    assert_eq!(category(&chain(&["Bear", "BaseNPC2"])), "Bear");
    assert_eq!(category(&chain(&["Wolf2", "BaseNPC2"])), "Wolf");
    assert_eq!(category(&chain(&["AutoTurret", "BaseEntity"])), "entity");
}

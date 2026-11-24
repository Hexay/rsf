//! `at_rest` / `rest_unproven` pins (rsf_server::item_physics::rest_pins): entities that got no
//! `EntityPosition` on any connection in the window. One is at rest when a connection proves it
//! was watched the whole window: shown before the window opened, never destroyed for it, the
//! connection in game to the window's end and never leaving the body's group (a group leave hides
//! the group's entities without an `EntityDestroy`). The rest are unproven.

use std::collections::{BTreeSet, HashMap, HashSet};

use rsf_net::{Direction, Packet};
use serde_json::{Value, json};

use crate::plan::Plan;

/// One connection's view: its plan and the window on its session clock.
pub struct View<'a> {
    pub plan: &'a Plan,
    pub from: f64,
    pub to: f64,
    /// In game until the window's end.
    pub to_end: bool,
}

/// A group's: each member's window on its session clock.
pub fn of_group(g: &crate::group::Group) -> Value {
    let (from, to) = (g.origin(), g.merged.session.start + g.span.end);
    let views: Vec<View> = g
        .members
        .iter()
        .map(|m| {
            let s = m.plan.session.start;
            View { plan: &m.plan, from: from - s, to: to - s, to_end: m.life.end_reason == "window end" }
        })
        .collect();
    pins(&views)
}

/// A single life's: the life is the window.
pub fn of_life(plan: &Plan, life: &crate::plan::Life) -> Value {
    pins(&[View { plan, from: life.finish_loading, to: life.end, to_end: true }])
}

pub fn pins(views: &[View]) -> Value {
    let mut moved: HashSet<u64> = HashSet::new();
    let mut seen: BTreeSet<u64> = BTreeSet::new();
    let mut proven: BTreeSet<u64> = BTreeSet::new();
    for v in views {
        // uid → (shown since before the window and never hidden, its last group)
        let mut shown: HashMap<u64, (bool, u32)> = HashMap::new();
        for p in v.plan.session.packets.iter().filter(|p| p.dir == Direction::ServerToClient && p.t <= v.to) {
            let early = p.t <= v.from;
            match &p.packet {
                Some(Packet::Entities(e)) => {
                    if let Some(n) = &e.entity.base_networkable {
                        shown.entry(n.uid.0).or_insert((early, n.group)).1 = n.group;
                    }
                }
                Some(Packet::EntityPosition(e)) if !early => {
                    moved.insert(e.id);
                }
                Some(Packet::EntityDestroy(d)) if !early => {
                    if let Some(s) = shown.get_mut(&d.id) {
                        s.0 = false;
                    }
                }
                Some(Packet::EntityDestroy(d)) => {
                    shown.remove(&d.id);
                }
                Some(Packet::GroupLeave(g)) if !early => shown.values_mut().filter(|s| s.1 == g.0).for_each(|s| s.0 = false),
                Some(Packet::GroupLeave(g)) => shown.retain(|_, s| s.1 != g.0),
                _ => {}
            }
        }
        if v.to_end {
            proven.extend(shown.iter().filter(|&(_, s)| s.0).map(|(&uid, _)| uid));
        }
        seen.extend(shown.into_keys());
    }
    let at_rest: BTreeSet<u64> = proven.iter().copied().filter(|u| !moved.contains(u)).collect();
    let unproven: Vec<u64> = seen.into_iter().filter(|u| !moved.contains(u) && !at_rest.contains(u)).collect();
    json!({ "at_rest": at_rest, "rest_unproven": unproven })
}

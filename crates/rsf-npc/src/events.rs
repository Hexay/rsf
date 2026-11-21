//! `AIEvents.Tick`: tick every event of the current container, then evaluate them in order with
//! `And` blocks; the first passing event with a trigger state wins.

use crate::event::{Event, EventKind, Status};
use crate::host::Host;
use crate::memory::Memory;

/// A passing event's [`Event::trigger_state_change`]: (`TriggerStateContainerID`, its `ID`).
pub type Trigger = (i32, i32);

fn is_and(e: Option<&Event>) -> bool {
    e.is_some_and(|e| e.kind == EventKind::And)
}

/// port: AIEvents.Tick
pub fn tick(
    events: &mut [Event],
    h: &mut dyn Host,
    m: &mut Memory,
    owner: u64,
    aggro: f32,
    delta: f32,
    status: Status,
) -> Option<Trigger> {
    for e in events.iter_mut() {
        e.tick(delta);
    }
    let n = events.len();
    let mut in_block = false;
    let mut i = 0;
    while i < n {
        let next_and = is_and(events.get(i + 1));
        if next_and && !in_block {
            in_block = true;
        }
        let e = &mut events[i];
        if e.kind != EventKind::And {
            if e.should_execute {
                e.execute(h, m, owner, aggro, status);
                e.post_execute();
            }
            if in_block {
                if e.result {
                    if !next_and {
                        in_block = false;
                        if e.has_valid_trigger() {
                            return Some(e.trigger_state_change(e.id));
                        }
                    }
                } else {
                    in_block = false;
                    i = next_block(events, i).wrapping_sub(1);
                }
            } else if e.result && e.has_valid_trigger() {
                return Some(e.trigger_state_change(e.id));
            }
        }
        i = i.wrapping_add(1);
    }
    None
}

/// port: AIEvents.FindNextEventBlock
fn next_block(events: &[Event], from: usize) -> usize {
    let n = events.len();
    (from..n)
        .find(|&j| j + 1 < n && events[j + 1].kind != EventKind::And && events[j].kind != EventKind::And)
        .map_or(n + 1, |j| j + 1)
}

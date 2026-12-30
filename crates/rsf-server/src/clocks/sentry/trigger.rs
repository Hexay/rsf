//! A replayed sentry's `targetTrigger.entityContents`, from the entries and exits vanilla recorded (`rsf.pins`
//! `clock_ticks` `real_read`, tools/tap TurretTriggerTap). A capture without them leaves the trigger to ours' physics.

use std::collections::{HashMap, VecDeque};

use bevy_ecs::prelude::*;

use super::scan::base_player;
use super::scan_clock::ScanClock;
use crate::clocks::pins::Tick;
use crate::entity::{NetId, NetIndex};

pub const ENTER: &str = "TriggerBase.OnEntityEnter";
pub const LEAVE: &str = "TriggerBase.OnEntityLeave";
/// At a mark: `lastScanTime`'s double bits (high, low), `authDirty`, the target's net id (for diagnosis), then the contents.
pub const HELD: &str = "AutoTurret.targetTrigger";

fn is_entry(t: &Tick) -> bool {
    matches!(t.state.as_deref(), Some(ENTER | LEAVE | HELD))
}

/// Whether the capture recorded the triggers' entries.
pub fn recorded(reads: &HashMap<String, VecDeque<Tick>>) -> bool {
    reads.values().flatten().any(is_entry)
}

/// `HashSet<BaseEntity>` by net id, in enumeration order: an add takes the slot freed last, an emptied set starts over.
// TODO(exact): slots already free at the mark (the record holds the enumeration only)
#[derive(Debug, Clone, Default)]
pub struct Contents {
    slots: Vec<Option<u32>>,
    free: Vec<usize>,
    marked: bool,
}

impl Contents {
    pub fn ids(&self) -> impl Iterator<Item = u32> + '_ {
        self.slots.iter().flatten().copied()
    }

    pub fn is_empty(&self) -> bool {
        self.ids().next().is_none()
    }

    pub fn entities(&self, world: &World) -> Vec<Entity> {
        self.ids().filter_map(|id| entity(world, id)).collect()
    }

    fn add(&mut self, id: u32) {
        if self.ids().any(|x| x == id) {
            return;
        }
        match self.free.pop() {
            Some(k) => self.slots[k] = Some(id),
            None => self.slots.push(Some(id)),
        }
    }

    fn remove(&mut self, id: u32) {
        let Some(k) = self.slots.iter().position(|&x| x == Some(id)) else { return };
        self.slots[k] = None;
        self.free.push(k);
        if self.is_empty() {
            self.slots.clear();
            self.free.clear();
        }
    }

    /// Takes the records up to `now` (`Time.time`): the first mark's state, then each entry and exit after it.
    pub fn follow(&mut self, world: &World, clock: &mut ScanClock, reads: &mut VecDeque<Tick>, now: f32) {
        reads.retain(|t| {
            let due = is_entry(t) && t.at() <= now;
            if due {
                self.apply(world, clock, t);
            }
            !due
        });
    }

    fn apply(&mut self, world: &World, clock: &mut ScanClock, t: &Tick) {
        let at = t.at();
        match (t.state.as_deref(), &t.rts[..]) {
            (Some(HELD), &[high, low, dirty, _, ref ids @ ..]) if !self.marked => {
                *self = Self { slots: ids.iter().copied().map(Some).collect(), free: Vec::new(), marked: true };
                clock.restore(f64::from_bits(u64::from(high) << 32 | u64::from(low)), (dirty != 0).then_some(at));
            }
            (Some(ENTER), &[id]) => {
                self.add(id);
                // OnEntityEnterTrigger: sentries authorize nobody
                if entity(world, id).is_some_and(|e| base_player(world, e)) {
                    clock.set_dirty(Some(at));
                }
            }
            (Some(LEAVE), &[id]) => self.remove(id),
            _ => {}
        }
        clock.occupy(at, !self.is_empty());
    }
}

fn entity(world: &World, id: u32) -> Option<Entity> {
    world.get_resource::<NetIndex>()?.0.get(&NetId(u64::from(id))).copied()
}

//! A replayed turret's (sentry's or player's) `targetTrigger.entityContents`, from the entries and exits vanilla recorded (`rsf.pins`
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

    /// A sentry's [`Contents::take`]: its timer follows.
    pub fn follow(&mut self, world: &World, clock: &mut ScanClock, reads: &mut VecDeque<Tick>, now: f32) {
        for Change { at, event, occupied } in self.take(world, reads, now) {
            match event {
                Event::Marked { scanned, dirty } => clock.restore(scanned, dirty.then_some(at)),
                // OnEntityEnterTrigger: sentries authorize nobody
                Event::Entered(e) if base_player(world, e) => clock.set_dirty(Some(at)),
                Event::Entered(_) | Event::Other => {}
            }
            clock.occupy(at, occupied);
        }
    }

    /// Takes the records up to `now` (`Time.time`): the first mark's state, then each entry and exit after it.
    pub fn take(&mut self, world: &World, reads: &mut VecDeque<Tick>, now: f32) -> Vec<Change> {
        let mut changes = Vec::new();
        reads.retain(|t| {
            let due = is_entry(t) && t.at() <= now;
            if due {
                let event = self.apply(world, t);
                changes.push(Change { at: t.at(), event, occupied: !self.is_empty() });
            }
            !due
        });
        changes
    }

    fn apply(&mut self, world: &World, t: &Tick) -> Event {
        match (t.state.as_deref(), &t.rts[..]) {
            (Some(HELD), &[high, low, dirty, _, ref ids @ ..]) if !self.marked => {
                *self = Self { slots: ids.iter().copied().map(Some).collect(), free: Vec::new(), marked: true };
                return Event::Marked { scanned: f64::from_bits(u64::from(high) << 32 | u64::from(low)), dirty: dirty != 0 };
            }
            (Some(ENTER), &[id]) => {
                self.add(id);
                return entity(world, id).map_or(Event::Other, Event::Entered);
            }
            (Some(LEAVE), &[id]) => self.remove(id),
            _ => {}
        }
        Event::Other
    }
}

/// A record taken: when, and whether the trigger holds someone after it.
#[derive(Debug)]
pub struct Change {
    pub at: f32,
    pub event: Event,
    pub occupied: bool,
}

#[derive(Debug)]
pub enum Event {
    /// The first mark's `lastScanTime` and `authDirty`.
    Marked { scanned: f64, dirty: bool },
    Entered(Entity),
    /// An exit, a later mark, or an entity ours lacks.
    Other,
}

fn entity(world: &World, id: u32) -> Option<Entity> {
    world.get_resource::<NetIndex>()?.0.get(&NetId(u64::from(id))).copied()
}

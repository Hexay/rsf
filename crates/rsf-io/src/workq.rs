//! Facepunch's `PersistentObjectWorkQueue<T>` over a `ListHashSet` (Facepunch.System): `Remove`
//! moves the last member into the hole (`RemoveUnordered`), and `RunList` starts at `currentIndex`
//! and runs `count` jobs taken at the start, reading the live buffer (a slot emptied mid-run is
//! skipped). Budgets are wall time; the tap's RSF_DETERMINISM runs every list to the end
//! (tools/tap/src/WorkQueues.cs), as this does.

use crate::graph::Io;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct WorkQueue {
    pub vals: Vec<u64>,
    pub current: usize,
}

impl WorkQueue {
    /// port: PersistentObjectWorkQueue.Add (`ShouldAdd` is always true for the IO queues)
    pub fn add(&mut self, id: u64) {
        if !self.contains(id) {
            self.vals.push(id);
        }
    }

    /// port: PersistentObjectWorkQueue.Remove (ListHashSet.Remove: swap with the last)
    pub fn remove(&mut self, id: u64) {
        if let Some(i) = self.vals.iter().position(|&v| v == id) {
            self.vals.swap_remove(i);
        }
    }

    pub fn contains(&self, id: u64) -> bool {
        self.vals.contains(&id)
    }
}

/// The IO classes' work queues, by the order `ServerMgr.Update` runs them in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Which {
    /// `ElectricBattery.DischargeQueue`.
    Discharge,
    /// `SolarPanel.WorkQueue`.
    Solar,
    /// `WaterCatcher.CollectWorkQueue`.
    Catcher,
    /// `ElectricWaterWheel.UpdateWorkQueue` (after the AI and industrial queues).
    Wheel,
}

/// The queues' static instances.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Queues {
    pub discharge: WorkQueue,
    pub solar: WorkQueue,
    pub catcher: WorkQueue,
    pub wheel: WorkQueue,
}

impl Queues {
    pub fn get(&mut self, w: Which) -> &mut WorkQueue {
        match w {
            Which::Discharge => &mut self.discharge,
            Which::Solar => &mut self.solar,
            Which::Catcher => &mut self.catcher,
            Which::Wheel => &mut self.wheel,
        }
    }

    /// Drops `id` from every queue (`DoServerDestroy`).
    pub fn forget(&mut self, id: u64) {
        for w in [Which::Discharge, Which::Solar, Which::Catcher, Which::Wheel] {
            self.get(w).remove(id);
        }
    }
}

/// port: PersistentObjectWorkQueue.RunList — every member once from `currentIndex`, through `job`.
pub fn run_list<E: ?Sized>(io: &mut Io, env: &mut E, w: Which, job: fn(&mut Io, &mut E, u64)) {
    let count = io.work.get(w).vals.len();
    if count == 0 {
        return;
    }
    let q = io.work.get(w);
    if q.current >= count {
        q.current = 0;
    }
    let start = q.current;
    for _ in 0..count {
        let q = io.work.get(w);
        let val = q.vals.get(q.current).copied();
        // a slot emptied mid-run (a job's Remove) reads null
        if let Some(id) = val {
            job(io, env, id);
        }
        let q = io.work.get(w);
        q.current += 1;
        if q.current >= count {
            q.current = 0;
        }
        if q.current == start {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remove_moves_the_last_into_the_hole() {
        let mut q = WorkQueue::default();
        for id in [1, 2, 3, 4] {
            q.add(id);
        }
        q.add(2);
        q.remove(2);
        assert_eq!(q.vals, [1, 4, 3]);
    }
}

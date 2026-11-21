//! `AIThinkManager`: the three round-robin think queues (human, animal, pet), each a process
//! `ListHashSet` with a deferred removal set, worked within a per-frame real-time budget.

/// Facepunch `ListHashSet<T>`: insertion order; `Remove` moves the last member into the hole.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ListHashSet {
    pub vals: Vec<u64>,
}

impl ListHashSet {
    /// `Add`: `false` where vanilla's `Dictionary.Add` throws on a duplicate (nothing added).
    pub fn add(&mut self, v: u64) -> bool {
        if self.vals.contains(&v) {
            return false;
        }
        self.vals.push(v);
        true
    }

    pub fn try_add(&mut self, v: u64) -> bool {
        self.add(v)
    }

    pub fn remove(&mut self, v: u64) -> bool {
        let Some(i) = self.vals.iter().position(|&x| x == v) else { return false };
        self.vals.swap_remove(i);
        true
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueueType {
    Human,
    Animal,
    Pets,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Queue {
    pub process: ListHashSet,
    pub removal: ListHashSet,
    /// `lastIndex` / `lastAnimalIndex` / `lastPetIndex`
    pub last: i32,
}

/// The manager's statics; budgets are the `ai.framebudgetms` / `animalframebudgetms` /
/// `petframebudgetms` server vars.
#[derive(Debug, Clone, PartialEq)]
pub struct ThinkManager {
    pub human: Queue,
    pub animal: Queue,
    pub pet: Queue,
    pub frame_budget_ms: f32,
    pub animal_frame_budget_ms: f32,
    pub pet_frame_budget_ms: f32,
}

impl Default for ThinkManager {
    fn default() -> Self {
        Self {
            human: Queue::default(),
            animal: Queue::default(),
            pet: Queue::default(),
            frame_budget_ms: 2.0,
            animal_frame_budget_ms: 2.0,
            pet_frame_budget_ms: 1.0,
        }
    }
}

pub trait ThinkHost {
    /// `Time.realtimeSinceStartup` (each read is a new sample).
    fn realtime(&mut self) -> f32;
    /// `IThinker.TryThink()`; `Err` = it threw (logged as a warning, processing goes on).
    fn try_think(&mut self, thinker: u64) -> Result<(), String>;
    /// `AIInformationZone.BudgetedTick()` (fix-port-ai's zone_life.rs).
    fn zone_budgeted_tick(&mut self);
    fn log_warning(&mut self, _msg: &str) {}
}

/// port: AIThinkManager.DoRemoval
pub fn do_removal(q: &mut Queue) {
    if q.removal.vals.is_empty() {
        return;
    }
    for &t in &q.removal.vals {
        q.process.remove(t);
    }
    q.removal.vals.clear();
}

/// port: AIThinkManager.DoProcessing — from `last` on until the queue ends or the budget is spent;
/// the cursor wraps to 0 only at the end.
pub fn do_processing(h: &mut dyn ThinkHost, q: &mut Queue, budget_seconds: f32) {
    let start = h.realtime();
    while (q.last as usize) < q.process.vals.len() && f64::from(h.realtime()) < f64::from(start) + f64::from(budget_seconds) {
        let t = q.process.vals[q.last as usize];
        if let Err(e) = h.try_think(t) {
            h.log_warning(&e);
        }
        q.last += 1;
    }
    if q.last as usize >= q.process.vals.len() {
        q.last = 0;
    }
}

impl ThinkManager {
    /// port: AIThinkManager.ProcessQueue — removals first; the human queue ticks the zones between.
    pub fn process_queue(&mut self, h: &mut dyn ThinkHost, ty: QueueType) {
        let (q, budget_ms) = match ty {
            QueueType::Human => (&mut self.human, self.frame_budget_ms),
            QueueType::Pets => (&mut self.pet, self.pet_frame_budget_ms),
            QueueType::Animal => (&mut self.animal, self.animal_frame_budget_ms),
        };
        do_removal(q);
        if ty == QueueType::Human {
            h.zone_budgeted_tick();
        }
        do_processing(h, q, budget_ms / 1000.0);
    }

    /// port: AIThinkManager.Add
    pub fn add(&mut self, t: u64) -> bool {
        self.human.process.add(t)
    }

    /// port: AIThinkManager.Remove
    pub fn remove(&mut self, t: u64) {
        self.human.removal.try_add(t);
    }

    /// port: AIThinkManager.AddAnimal
    pub fn add_animal(&mut self, t: u64) -> bool {
        self.animal.process.add(t)
    }

    /// port: AIThinkManager.RemoveAnimal
    pub fn remove_animal(&mut self, t: u64) {
        self.animal.removal.try_add(t);
    }

    /// port: AIThinkManager.AddPet
    pub fn add_pet(&mut self, t: u64) -> bool {
        self.pet.process.add(t)
    }

    /// port: AIThinkManager.RemovePet
    pub fn remove_pet(&mut self, t: u64) {
        self.pet.removal.try_add(t);
    }
}

#[cfg(test)]
#[path = "think_tests.rs"]
mod tests;

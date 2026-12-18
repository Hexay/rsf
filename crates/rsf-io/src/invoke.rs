//! Facepunch's InvokeHandler for IO entities: `curList` in swap-remove order, `addList`/`delList`
//! applied around each tick (decomp `InvokeHandlerBase.LateUpdate`). Times are `Time.time`.

use crate::graph::Io;

/// A repeat's jitter source: `(id, name, random)` → a draw in `[-random, random]`.
pub type Jitter<'a> = &'a mut dyn FnMut(u64, &str, f32) -> f32;

#[derive(Debug, Clone, PartialEq)]
pub struct Action {
    pub id: u64,
    /// Vanilla method name (what `IsInvoking` and the vector probes key on).
    pub name: String,
    pub initial: f32,
    /// < 0: one-shot.
    pub repeat: f32,
    pub random: f32,
}

#[derive(Debug, Clone, Default)]
pub struct Invokes {
    /// `curList`: action and due time.
    cur: Vec<(Action, f32)>,
    add: Vec<Action>,
    del: Vec<Action>,
}

fn same(a: &Action, id: u64, name: &str) -> bool {
    a.id == id && a.name == name
}

impl Invokes {
    /// `QueueAdd`.
    fn queue_add(&mut self, a: Action) {
        self.del.retain(|x| !same(x, a.id, &a.name));
        self.add.retain(|x| !same(x, a.id, &a.name));
        self.add.push(a);
    }

    /// `QueueRemove`.
    fn queue_remove(&mut self, id: u64, name: &str) {
        let Some(a) = self.find(id, name) else { return };
        self.del.retain(|x| !same(x, id, name));
        self.add.retain(|x| !same(x, id, name));
        self.del.push(a);
    }

    fn find(&self, id: u64, name: &str) -> Option<Action> {
        self.cur.iter().map(|(a, _)| a).chain(&self.add).find(|a| same(a, id, name)).cloned()
    }

    pub fn is_empty(&self) -> bool {
        self.cur.is_empty() && self.add.is_empty() && self.del.is_empty()
    }

    /// `IsInvoking`.
    pub fn is_invoking(&self, id: u64, name: &str) -> bool {
        if self.del.iter().any(|a| same(a, id, name)) {
            return false;
        }
        self.cur.iter().any(|(a, _)| same(a, id, name)) || self.add.iter().any(|a| same(a, id, name))
    }

    /// `ListDictionary.Remove`: the last entry takes the removed one's place.
    fn cur_remove(&mut self, id: u64, name: &str) {
        if let Some(i) = self.cur.iter().position(|(a, _)| same(a, id, name)) {
            self.cur.swap_remove(i);
        }
    }

    fn apply_adds(&mut self, time: f32) {
        for a in std::mem::take(&mut self.add) {
            self.cur_remove(a.id, &a.name);
            let due = time + a.initial;
            self.cur.push((a, due));
        }
    }

    fn apply_removes(&mut self) {
        for a in std::mem::take(&mut self.del) {
            self.cur_remove(a.id, &a.name);
        }
    }

    /// The names pending on `id`, for the vector probes' `inv`.
    pub fn names(&self, id: u64) -> Vec<String> {
        let mut v: Vec<String> = self.cur.iter().map(|(a, _)| a).chain(&self.add).filter(|a| a.id == id && !self.del.contains(a)).map(|a| a.name.clone()).collect();
        v.sort();
        v.dedup();
        v
    }

    /// A pending action known only by name (a vector's `inv`): never due.
    pub fn seed(&mut self, id: u64, name: &str) {
        let a = Action { id, name: name.to_string(), initial: 0.0, repeat: -1.0, random: 0.0 };
        self.cur.push((a, f32::INFINITY));
    }

    /// Drops every pending action of `id` (entity destroyed: its sender is null).
    pub fn forget(&mut self, id: u64) {
        self.cur.retain(|(a, _)| a.id != id);
        self.add.retain(|a| a.id != id);
        self.del.retain(|a| a.id != id);
    }
}

impl Io {
    fn queue(&mut self, id: u64, name: &str, initial: f32, repeat: f32, random: f32) {
        self.invokes.queue_add(Action { id, name: name.to_string(), initial, repeat, random });
    }

    /// `Invoke(action, time)`.
    pub fn invoke_in(&mut self, id: u64, name: &str, time: f32) {
        self.queue(id, name, time, -1.0, 0.0);
    }

    /// `InvokeRepeating(action, time, repeat)`.
    pub fn invoke_repeating(&mut self, id: u64, name: &str, time: f32, repeat: f32) {
        self.queue(id, name, time, repeat, 0.0);
    }

    /// `InvokeRandomized(action, time, repeat, random)`.
    pub fn invoke_randomized(&mut self, id: u64, name: &str, time: f32, repeat: f32, random: f32) {
        self.queue(id, name, time, repeat, random);
    }

    pub fn cancel_invoke(&mut self, id: u64, name: &str) {
        self.invokes.queue_remove(id, name);
    }

    pub fn is_invoking(&self, id: u64, name: &str) -> bool {
        self.invokes.is_invoking(id, name)
    }

    /// An action queued since the last tick (still in `addList`), handed to the host's handler:
    /// removed, its initial delay returned.
    pub fn take_queued(&mut self, id: u64, name: &str) -> Option<f32> {
        let i = self.invokes.add.iter().position(|a| same(a, id, name))?;
        Some(self.invokes.add.remove(i).initial)
    }

    /// Every queued action named `name`, out of the queue in queue order: `(id, initial)`.
    pub fn take_queued_named(&mut self, name: &str) -> Vec<(u64, f32)> {
        let (taken, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut self.invokes.add).into_iter().partition(|a| a.name == name);
        self.invokes.add = kept;
        taken.into_iter().map(|a| (a.id, a.initial)).collect()
    }

    /// `InvokeHandler.LateUpdate` at `self.clock.time`: runs each due action through `run`
    /// (`run(io, id, name)`), in curList order. A destroyed sender's actions are dropped. A
    /// repeat's `Random.Range(-random, random)` comes from `jitter(id, name, random)` (the host's
    /// shared stream), else from [`Io::rng`].
    pub fn tick_invokes(&mut self, run: &mut dyn FnMut(&mut Io, u64, &str), mut jitter: Option<Jitter>) {
        let time = self.clock.time;
        self.invokes.apply_removes();
        self.invokes.apply_adds(time);
        // actions only queue adds/removes while the tick runs: curList keeps its order
        for i in 0..self.invokes.cur.len() {
            let (a, due) = self.invokes.cur[i].clone();
            if time < due {
                continue;
            }
            let alive = self.nodes.get(&a.id).is_some_and(|n| !n.destroyed);
            if !alive || self.invokes.del.contains(&a) {
                self.invokes.queue_remove(a.id, &a.name);
                continue;
            }
            if a.repeat >= 0.0 {
                let late = time - due;
                // Mono sums in double and rounds once (rsf-server `invoke_handler::reschedule`)
                let mut next = (f64::from(time) + f64::from(a.repeat) - f64::from(late % a.repeat)) as f32;
                if a.random > 0.0 {
                    next += match (jitter.as_mut(), self.draws.as_mut()) {
                        (Some(j), _) => j(a.id, &a.name, a.random),
                        (None, Some(d)) => d.0.jitter(a.id, &a.name, a.random),
                        (None, None) => self.rng.range(-a.random, a.random),
                    };
                }
                self.invokes.cur[i].1 = next;
            } else {
                self.invokes.queue_remove(a.id, &a.name);
            }
            run(self, a.id, &a.name);
        }
        self.invokes.apply_removes();
        self.invokes.apply_adds(time);
    }
}

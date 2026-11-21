use super::*;

struct T {
    clock: Vec<f32>,
    thought: Vec<u64>,
    throws: u64,
    log: Vec<String>,
}

impl T {
    fn new(clock: &[f32]) -> Self {
        Self { clock: clock.iter().rev().copied().collect(), thought: Vec::new(), throws: 0, log: Vec::new() }
    }
}

impl ThinkHost for T {
    fn realtime(&mut self) -> f32 {
        self.clock.pop().unwrap_or(f32::MAX)
    }
    fn try_think(&mut self, t: u64) -> Result<(), String> {
        self.thought.push(t);
        if t == self.throws { Err(format!("boom {t}")) } else { Ok(()) }
    }
    fn zone_budgeted_tick(&mut self) {
        self.log.push("zones".into());
    }
    fn log_warning(&mut self, m: &str) {
        self.log.push(m.into());
    }
}

#[test]
fn list_hash_set_swap_removes() {
    let mut s = ListHashSet::default();
    for v in [1, 2, 3, 4] {
        assert!(s.add(v));
    }
    assert!(!s.add(2));
    assert!(s.remove(2));
    assert_eq!(s.vals, [1, 4, 3]);
    assert!(!s.remove(9));
}

#[test]
fn removals_apply_before_the_zone_tick_and_processing() {
    let mut m = ThinkManager::default();
    for t in [1, 2, 3] {
        m.add(t);
    }
    m.remove(1);
    m.remove(1);
    let mut h = T::new(&[0.0, 0.0, 0.0, 0.0]);
    m.process_queue(&mut h, QueueType::Human);
    assert_eq!(h.log, ["zones"]);
    assert_eq!(h.thought, [3, 2], "3 swapped into 1's slot");
    assert_eq!(m.human.last, 0, "wrapped at the end");
    assert!(m.human.removal.vals.is_empty());
}

#[test]
fn budget_stops_midway_and_resumes_there() {
    let mut m = ThinkManager::default();
    for t in [1, 2, 3] {
        m.add_pet(t);
    }
    // start 0, then 0 (think 1), 0.002 >= 0.001: stop.
    let mut h = T::new(&[0.0, 0.0, 0.002]);
    m.process_queue(&mut h, QueueType::Pets);
    assert_eq!((h.thought.as_slice(), m.pet.last), (&[1][..], 1));
    let mut h = T::new(&[1.0, 1.0, 1.0, 1.0]);
    h.throws = 2;
    m.process_queue(&mut h, QueueType::Pets);
    assert_eq!(h.thought, [2, 3]);
    assert_eq!(h.log, ["boom 2"], "no zone tick off the human queue");
    assert_eq!(m.pet.last, 0);
}

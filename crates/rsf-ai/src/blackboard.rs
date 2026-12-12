//! `BlackboardComponent`: named facts with a count and an expiry (`Time.time`). Its
//! `CleanExpiredFacts` repeats every 1 s from a `Random.value` phase drawn at `InitShared` (the host's).

/// `factDuration`.
pub const FACT_DURATION: f32 = 30.0;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Blackboard {
    /// (fact, count, expiry); insertion order, as the dictionary's.
    pub facts: Vec<(String, i32, f32)>,
}

impl Blackboard {
    fn slot(&mut self, k: &str) -> Option<&mut (String, i32, f32)> {
        self.facts.iter_mut().find(|f| f.0 == k)
    }

    /// port: Rust.Ai.Gen2.BlackboardComponent.Add
    pub fn add(&mut self, time: f32, k: &str, duration: f32) {
        if self.slot(k).is_none() {
            self.facts.push((k.into(), 1, time + duration));
        }
    }

    /// port: Rust.Ai.Gen2.BlackboardComponent.Increment
    pub fn increment(&mut self, time: f32, k: &str, duration: f32) {
        match self.slot(k) {
            Some(f) => {
                f.1 += 1;
                f.2 = time + duration;
            }
            None => self.facts.push((k.into(), 1, time + duration)),
        }
    }

    /// port: Rust.Ai.Gen2.BlackboardComponent.Remove
    pub fn remove(&mut self, k: &str) {
        self.facts.retain(|f| f.0 != k);
    }

    /// port: Rust.Ai.Gen2.BlackboardComponent.Clear
    pub fn clear(&mut self) {
        self.facts.clear();
    }

    /// port: Rust.Ai.Gen2.BlackboardComponent.Has
    pub fn has(&self, k: &str) -> bool {
        self.facts.iter().any(|f| f.0 == k)
    }

    /// port: Rust.Ai.Gen2.BlackboardComponent.Count
    pub fn count(&self, k: &str) -> Option<i32> {
        self.facts.iter().find(|f| f.0 == k).map(|f| f.1)
    }

    /// port: Rust.Ai.Gen2.BlackboardComponent.CleanExpiredFacts
    pub fn clean_expired(&mut self, time: f32) {
        self.facts.retain(|f| f.2 >= time);
    }
}

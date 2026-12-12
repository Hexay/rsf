//! `SeekerTarget.seekerTargets`: the static registry homing projectiles pick targets from, keyed
//! by the owner's net id, in C# `Dictionary` enumeration order.

/// `SeekerTarget.SeekerStrength`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum SeekerStrength {
    Off = 0,
    Low = 100,
    Medium = 200,
    High = 1000,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SeekerTarget {
    pub strength: SeekerStrength,
    pub owner: u64,
}

/// A `Dictionary<ISeekerTargetOwner, SeekerTarget>`: entries in slot order, a removed slot goes on
/// a LIFO free list that the next `Add` takes first (what enumeration order follows).
#[derive(Debug, Clone, Default)]
pub struct SeekerTargets {
    slots: Vec<Option<SeekerTarget>>,
    free: Vec<usize>,
}

impl SeekerTargets {
    pub fn contains(&self, owner: u64) -> bool {
        self.slots.iter().flatten().any(|t| t.owner == owner)
    }

    /// The targets in `foreach` order.
    pub fn iter(&self) -> impl Iterator<Item = &SeekerTarget> {
        self.slots.iter().flatten()
    }

    fn add(&mut self, t: SeekerTarget) {
        match self.free.pop() {
            Some(i) => self.slots[i] = Some(t),
            None => self.slots.push(Some(t)),
        }
    }

    fn remove(&mut self, owner: u64) {
        if let Some(i) = self.slots.iter().position(|s| s.is_some_and(|t| t.owner == owner)) {
            self.slots[i] = None;
            self.free.push(i);
        }
    }

    /// port: SeekerTarget.SetSeekerTarget — OFF removes the owner; any other strength adds it once
    /// (an owner already in keeps its first strength).
    pub fn set_seeker_target(&mut self, owner: u64, strength: SeekerStrength) {
        if strength == SeekerStrength::Off {
            if self.contains(owner) {
                self.remove(owner);
            }
        } else if !self.contains(owner) {
            self.add(SeekerTarget { strength, owner });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn owners(s: &SeekerTargets) -> Vec<u64> {
        s.iter().map(|t| t.owner).collect()
    }

    #[test]
    fn off_removes_and_add_keeps_first_strength() {
        let mut s = SeekerTargets::default();
        s.set_seeker_target(1, SeekerStrength::Medium);
        s.set_seeker_target(1, SeekerStrength::High);
        assert_eq!(s.iter().next().map(|t| t.strength), Some(SeekerStrength::Medium));
        s.set_seeker_target(1, SeekerStrength::Off);
        s.set_seeker_target(2, SeekerStrength::Off);
        assert!(owners(&s).is_empty());
    }

    #[test]
    fn freed_slots_are_reused_last_freed_first() {
        let mut s = SeekerTargets::default();
        for o in 1..=4 {
            s.set_seeker_target(o, SeekerStrength::Low);
        }
        s.set_seeker_target(1, SeekerStrength::Off);
        s.set_seeker_target(3, SeekerStrength::Off);
        s.set_seeker_target(5, SeekerStrength::High);
        s.set_seeker_target(6, SeekerStrength::High);
        s.set_seeker_target(7, SeekerStrength::High);
        assert_eq!(owners(&s), vec![6, 2, 5, 4, 7]);
    }
}

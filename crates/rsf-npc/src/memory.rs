//! `AIMemory` / `AIMemoryBank<T>`: 8 slots per bank, set times on `Time.realtimeSinceStartup`.
//! Slots by convention (BaseAIBrain/AIEvents): entity 4 = owner, 5 = pet owner / player, 6 = group
//! leader; position 4 = home (spawn), 5 = group roam root.

use rsf_ai::math::V3;

pub const SLOTS: usize = 8;

#[derive(Debug, Clone, PartialEq)]
pub struct Bank<T> {
    pub slots: [Option<T>; SLOTS],
    pub set_at: [f32; SLOTS],
}

impl<T: Copy> Default for Bank<T> {
    fn default() -> Self {
        Self { slots: [None; SLOTS], set_at: [0.0; SLOTS] }
    }
}

fn slot(index: i32) -> Option<usize> {
    usize::try_from(index).ok().filter(|&i| i < SLOTS)
}

impl<T: Copy> Bank<T> {
    /// port: AIMemoryBank.Set
    pub fn set(&mut self, item: Option<T>, index: i32, realtime: f32) {
        if let Some(i) = slot(index) {
            self.slots[i] = item;
            self.set_at[i] = realtime;
        }
    }

    /// port: AIMemoryBank.Get
    pub fn get(&self, index: i32) -> Option<T> {
        slot(index).and_then(|i| self.slots[i])
    }

    /// port: AIMemoryBank.GetTimeSinceSet
    pub fn time_since_set(&self, index: i32, realtime: f32) -> f32 {
        slot(index).map_or(0.0, |i| realtime - self.set_at[i])
    }

    /// port: AIMemoryBank.Remove
    pub fn remove(&mut self, index: i32) {
        if let Some(i) = slot(index) {
            self.slots[i] = None;
        }
    }

    /// port: AIMemoryBank.Clear
    /// Gotcha: vanilla clears only slots 0–3.
    pub fn clear(&mut self) {
        for i in 0..4 {
            self.remove(i);
        }
    }
}

/// `AIMemory`. Entities are net ids; `AIPoint` holds the point's id in the host's table.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Memory {
    pub entity: Bank<u64>,
    pub position: Bank<V3>,
    pub ai_point: Bank<u64>,
}

impl Memory {
    /// port: AIMemory.Clear
    pub fn clear(&mut self) {
        self.entity.clear();
        self.position.clear();
        self.ai_point.clear();
    }
}

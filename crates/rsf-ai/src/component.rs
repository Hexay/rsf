//! Lazily cached sibling components (`_x ?? (_x = baseEntity.GetComponent<X>())`), by the host's
//! handle. A miss isn't cached: the next read asks again, as vanilla's null-coalescing does.

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Cached<T>(pub Option<T>);

impl<T: Copy> Cached<T> {
    pub fn get(&mut self, get_component: impl FnOnce() -> Option<T>) -> Option<T> {
        if self.0.is_none() {
            self.0 = get_component();
        }
        self.0
    }
}

/// `NPCNetworking`'s component reads.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct NpcNetworking {
    pub senses: Cached<u64>,
    pub agent: Cached<u64>,
}

impl NpcNetworking {
    /// port: NPCNetworking.get_Senses
    pub fn senses(&mut self, get_component: impl FnOnce() -> Option<u64>) -> Option<u64> {
        self.senses.get(get_component)
    }

    /// port: NPCNetworking.get_Agent
    pub fn agent(&mut self, get_component: impl FnOnce() -> Option<u64>) -> Option<u64> {
        self.agent.get(get_component)
    }
}

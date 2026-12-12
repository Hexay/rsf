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

/// `SenseComponent`'s component reads.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SenseComponent {
    /// `observerResolved` / `observer`.
    pub observer: Option<Option<u64>>,
    pub agent: Cached<u64>,
}

impl SenseComponent {
    /// port: Rust.Ai.Gen2.SenseComponent.get_Observer
    /// `baseEntity as ISenseObserver`, resolved once: unlike [`Cached`], a null is kept.
    pub fn observer(&mut self, as_observer: impl FnOnce() -> Option<u64>) -> Option<u64> {
        *self.observer.get_or_insert_with(as_observer)
    }

    /// port: Rust.Ai.Gen2.SenseComponent.get_Agent
    pub fn agent(&mut self, get_component: impl FnOnce() -> Option<u64>) -> Option<u64> {
        self.agent.get(get_component)
    }
}

/// `FSMComponent`'s component reads.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct FsmComponent {
    pub senses: Cached<u64>,
}

impl FsmComponent {
    /// port: Rust.Ai.Gen2.FSMComponent.get_Senses
    pub fn senses(&mut self, get_component: impl FnOnce() -> Option<u64>) -> Option<u64> {
        self.senses.get(get_component)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn observer_keeps_a_null_agent_asks_again() {
        let mut s = SenseComponent::default();
        assert_eq!(s.observer(|| None), None);
        assert_eq!(s.observer(|| Some(7)), None);
        assert_eq!(s.agent(|| None), None);
        assert_eq!(s.agent(|| Some(3)), Some(3));
        assert_eq!(s.agent(|| Some(4)), Some(3));
    }
}

//! `AIPoint` (base of `AICoverPoint` / `AIMovePoint`): who holds the point. Entity refs follow
//! Unity's `==`: a destroyed entity reads as null ([`PointHost::alive`]).

/// What the point ports ask the engine.
pub trait PointHost {
    /// The entity still exists (Unity `!= null`).
    fn alive(&mut self, ent: u64) -> bool;
    /// `CancelInvoke(ClearUsed)` on `point`.
    fn cancel_clear_used(&mut self, point: u64);
    /// `Invoke(ClearUsed, delay)` on `point`; when it fires the host calls [`AiPoint::clear_used`].
    fn invoke_clear_used(&mut self, point: u64, delay: f32);
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AiPoint {
    /// Host handle (the point's GameObject).
    pub id: u64,
    /// `currentUser`
    pub current_user: Option<u64>,
}

/// `UnityEngine.Object ==` over entity refs: both null-ish equal, one null-ish differs.
fn unity_eq(h: &mut dyn PointHost, a: Option<u64>, b: Option<u64>) -> bool {
    let a = a.filter(|&e| h.alive(e));
    let b = b.filter(|&e| h.alive(e));
    a == b
}

impl AiPoint {
    pub fn new(id: u64) -> Self {
        Self { id, current_user: None }
    }

    /// port: AIPoint.InUse
    pub fn in_use(&self, h: &mut dyn PointHost) -> bool {
        self.current_user.is_some_and(|u| h.alive(u))
    }

    /// port: AIPoint.IsUsedBy
    pub fn is_used_by(&self, h: &mut dyn PointHost, user: Option<u64>) -> bool {
        if !self.in_use(h) {
            return false;
        }
        if !user.is_some_and(|u| h.alive(u)) {
            return false;
        }
        unity_eq(h, user, self.current_user)
    }

    /// port: AIPoint.CanBeUsedBy
    pub fn can_be_used_by(&self, h: &mut dyn PointHost, user: Option<u64>) -> bool {
        if user.is_some_and(|u| h.alive(u)) && unity_eq(h, self.current_user, user) {
            return true;
        }
        !self.in_use(h)
    }

    /// port: AIPoint.SetUsedBy(BaseEntity,Single) — `ClearUsed` re-armed `duration` (default 5) on.
    pub fn set_used_by_for(&mut self, h: &mut dyn PointHost, user: Option<u64>, duration: f32) {
        self.current_user = user;
        h.cancel_clear_used(self.id);
        h.invoke_clear_used(self.id, duration);
    }

    /// port: AIPoint.SetUsedBy(BaseEntity)
    pub fn set_used_by(&mut self, user: Option<u64>) {
        self.current_user = user;
    }

    /// port: AIPoint.ClearUsed
    pub fn clear_used(&mut self) {
        self.current_user = None;
    }

    /// port: AIPoint.ClearIfUsedBy
    pub fn clear_if_used_by(&mut self, h: &mut dyn PointHost, user: Option<u64>) {
        if unity_eq(h, self.current_user, user) {
            self.clear_used();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct T {
        dead: Vec<u64>,
        log: Vec<String>,
    }

    impl PointHost for T {
        fn alive(&mut self, ent: u64) -> bool {
            !self.dead.contains(&ent)
        }
        fn cancel_clear_used(&mut self, p: u64) {
            self.log.push(format!("cancel {p}"));
        }
        fn invoke_clear_used(&mut self, p: u64, d: f32) {
            self.log.push(format!("invoke {p} {d}"));
        }
    }

    #[test]
    fn use_and_release() {
        let mut h = T::default();
        let mut p = AiPoint::new(1);
        assert!(p.can_be_used_by(&mut h, Some(5)) && p.can_be_used_by(&mut h, None));
        p.set_used_by_for(&mut h, Some(5), 5.0);
        assert_eq!(h.log, ["cancel 1", "invoke 1 5"]);
        assert!(p.is_used_by(&mut h, Some(5)) && !p.is_used_by(&mut h, Some(6)) && !p.is_used_by(&mut h, None));
        assert!(p.can_be_used_by(&mut h, Some(5)) && !p.can_be_used_by(&mut h, Some(6)));
        p.clear_if_used_by(&mut h, Some(6));
        assert_eq!(p.current_user, Some(5));
        p.clear_if_used_by(&mut h, Some(5));
        assert_eq!(p.current_user, None);
    }

    #[test]
    fn a_destroyed_user_reads_as_null() {
        let mut h = T { dead: vec![5], ..T::default() };
        let mut p = AiPoint { id: 1, current_user: Some(5) };
        assert!(!p.in_use(&mut h));
        assert!(p.can_be_used_by(&mut h, Some(6)));
        p.clear_if_used_by(&mut h, None);
        assert_eq!(p.current_user, None, "destroyed == null");
    }
}

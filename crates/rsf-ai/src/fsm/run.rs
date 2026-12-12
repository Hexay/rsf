//! `FSMComponent.Tick` / `SetState` / `EvaluateEndTransitions` / `TakeTransition`.

use super::{Fsm, Host, MAX_STATE_CHANGES, StateId, Status, TransId};

impl<H: Host> Fsm<H> {
    /// port: Rust.Ai.Gen2.FSMComponent.Tick
    pub fn tick(&mut self, host: &mut H) {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.FSMComponent.Tick");
        let now = host.now();
        if now < self.next_refresh {
            return;
        }
        self.next_refresh = now + f64::from(Self::refresh_interval(host.should_refresh_fast()));
        let last = self.last_tick_time(now);
        let dt = (now - last) as f32;
        self.last_tick = Some(now);
        host.on_ticked(dt);
        self.history.clear();
        if let Some((s, p, t)) = self.pending.take() {
            return self.set_state(host, s, p, t);
        }
        let Some(cur) = self.current else { return };
        let mut payload = H::Payload::default();
        for anc in self.ancestry(cur) {
            let list = self.states[anc.0 as usize].transitions.clone();
            for (t, dst) in list {
                if self.evaluate(host, t, &mut payload) && !self.inherited_self(anc, dst) {
                    return self.take_transition(host, Some(t), dst, payload);
                }
            }
        }
        let node = &mut self.states[cur.0 as usize];
        let status = host.update(&node.name, &mut node.data, dt);
        self.end_transitions(host, status);
    }

    /// port: Rust.Ai.Gen2.FSMComponent.EvaluateEndTransitions
    fn end_transitions(&mut self, host: &mut H, status: Status) {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.FSMComponent.EvaluateEndTransitions");
        if status == Status::NONE {
            return;
        }
        let Some(cur) = self.current else { return };
        let mut payload = H::Payload::default();
        for anc in self.ancestry(cur) {
            let list = self.states[anc.0 as usize].end.clone();
            for (t, dst, mask) in list {
                if mask != Status::ANY && mask != status {
                    continue;
                }
                let ok = t.is_none_or(|t| self.evaluate(host, t, &mut payload));
                if ok && !self.inherited_self(anc, dst) {
                    self.take_transition(host, t, dst, payload);
                    self.force_tick();
                    return;
                }
            }
        }
    }

    /// port: Rust.Ai.Gen2.FSMComponent.IsInheritedSelfTransition
    fn inherited_self(&self, declaring: StateId, dst: StateId) -> bool {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.FSMComponent.IsInheritedSelfTransition");
        self.current == Some(dst) && declaring != dst
    }

    /// port: Rust.Ai.Gen2.FSMComponent.TakeTransition
    fn take_transition(&mut self, host: &mut H, t: Option<TransId>, dst: StateId, payload: H::Payload) {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.FSMComponent.TakeTransition");
        let to = host.redirect(dst);
        if to != dst {
            return self.set_state(host, to, payload, None);
        }
        if let Some(t) = t {
            self.trans_taken(host, t);
        }
        self.set_state(host, dst, payload, t);
    }

    /// port: Rust.Ai.Gen2.FSMComponent.SetState
    pub fn set_state(&mut self, host: &mut H, new: StateId, payload: H::Payload, taken_by: Option<TransId>) {
        host.set_state_begin(&self.states[new.0 as usize].name);
        self.set_state_body(host, new, payload, taken_by);
        host.set_state_end();
    }

    fn set_state_body(&mut self, host: &mut H, new: StateId, payload: H::Payload, taken_by: Option<TransId>) {
        let new = host.redirect(new);
        self.pending = None;
        self.taken = taken_by;
        self.history.push(new);
        if self.history.len() > MAX_STATE_CHANGES {
            self.pending = Some((new, payload, taken_by));
            return;
        }
        if let Some(cur) = self.current {
            self.guards_of(cur, |fsm, t| fsm.trans_exit(host, t));
            let node = &mut self.states[cur.0 as usize];
            host.exit(&node.name, &mut node.data);
        }
        self.current = Some(new);
        self.guards_of(new, |fsm, t| fsm.trans_enter(host, t));
        let node = &mut self.states[new.0 as usize];
        host.entered(&node.name);
        let status = host.enter(&node.name, &mut node.data, &payload);
        if status != Status::FAILURE
            && let Some(t) = taken_by
        {
            self.trans_confirmed(host, t);
        }
        self.end_transitions(host, status);
    }

    /// Every guard on `s`'s ancestry, root first; per state its end guards, then its tick guards.
    fn guards_of(&mut self, s: StateId, mut f: impl FnMut(&mut Self, TransId)) {
        for anc in self.ancestry(s) {
            let node = &self.states[anc.0 as usize];
            let ts: Vec<TransId> =
                node.end.iter().filter_map(|e| e.0).chain(node.transitions.iter().map(|t| t.0)).collect();
            for t in ts {
                f(self, t);
            }
        }
    }
}

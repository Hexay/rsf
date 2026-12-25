//! `FSMComponent.Tick` / `SetState` / `EvaluateEndTransitions` / `TakeTransition`.

use super::{Fsm, Host, MAX_STATE_CHANGES, StateId, Status, TransId, TransKind};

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

    /// Spends the `Trans_Cooldown`s of recorded entries `hist` (state, time) at their times, as
    /// `OnTransitionTaken` did. A record doesn't name its transition: only a cooldown on every one that
    /// could have led there (from the state before, or any for the first entry) is known spent.
    pub fn spend_cooldowns(&mut self, hist: &[(StateId, f64)]) {
        for (i, &(to, at)) in hist.iter().enumerate() {
            // the start mark's rewrite of the same entry
            if i > 0 && hist[i - 1] == (to, at) {
                continue;
            }
            let from: Vec<StateId> = match i.checked_sub(1) {
                Some(p) => self.ancestry(hist[p].0),
                None => (0..self.states.len()).map(|i| StateId(i as u16)).collect(),
            };
            let into = self.ancestry(to);
            let mut spent: Option<Vec<TransId>> = None;
            for s in from {
                let node = &self.states[s.0 as usize];
                let ticks = node.transitions.iter().map(|t| (Some(t.0), t.1));
                let ends = node.end.iter().map(|e| (e.0, e.1));
                for (guard, _) in ticks.chain(ends).filter(|t| into.contains(&t.1)) {
                    let cools = guard.map_or_else(Vec::new, |g| self.cooldowns(g));
                    match &mut spent {
                        Some(v) => v.retain(|c| cools.contains(c)),
                        None => spent = Some(cools),
                    }
                }
            }
            for c in spent.unwrap_or_default() {
                if let TransKind::Cooldown { last, .. } = &mut self.trans[c.0 as usize].kind {
                    *last = Some(at);
                }
            }
        }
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

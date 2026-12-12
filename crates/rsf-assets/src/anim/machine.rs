//! One layer's state machine at run time: the state playing, the cross-fade into the next, and
//! which transitions may fire. Semantics follow Unity's documented Animator behaviour (Unity's
//! native code is not decompiled); docs/client/ANIMATION.md § Interpreter.

use super::graph::Graph;
use super::params::Params;
use crate::typed::Transition;

/// A state and its normalized time (unwrapped: 2.5 = half way through the third cycle).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Playing {
    pub state: usize,
    pub time: f32,
}

#[derive(Debug, Clone, PartialEq)]
enum Source {
    State(Playing),
    /// An interrupted cross-fade's blend, held still while the new destination fades in.
    Frozen(Vec<(Playing, f32)>),
}

/// Which transition list a fade came from, for its interruption rules.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Rule {
    /// `TransitionInterruptionSource`: 0 none, 1 source, 2 destination, 3 source then
    /// destination, 4 destination then source.
    interruption: i32,
    ordered: bool,
    /// The source state and the transition's index in its list.
    from: usize,
    index: usize,
}

#[derive(Debug, Clone, PartialEq)]
struct Fade {
    to: Playing,
    elapsed: f32,
    seconds: f32,
    /// None: any-state or script cross-fades (nothing interrupts them but any-state).
    rule: Option<Rule>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LayerRun {
    src: Source,
    fade: Option<Fade>,
}

/// Per state: (normalized time before this step, after it).
type Times<'a> = dyn Fn(usize) -> Option<(f32, f32)> + 'a;

/// Whether an exit time was reached during (prev, cur]. Below 1 it recurs every cycle.
pub fn crossed(prev: f32, cur: f32, exit: f32) -> bool {
    if exit < 1.0 {
        let at = (cur - exit).floor() + exit;
        at > prev && at <= cur
    } else {
        prev < exit && exit <= cur
    }
}

impl LayerRun {
    pub fn new(default_state: usize) -> Self {
        Self {
            src: Source::State(Playing { state: default_state, time: 0.0 }),
            fade: None,
        }
    }

    /// The state the layer is in or heading to (Unity's "next" state during a transition).
    pub fn target(&self) -> Option<Playing> {
        match (&self.fade, &self.src) {
            (Some(f), _) => Some(f.to),
            (None, Source::State(p)) => Some(*p),
            (None, Source::Frozen(_)) => None,
        }
    }

    pub fn in_transition(&self) -> bool {
        self.fade.is_some()
    }

    /// Weighted states, summing to 1.
    pub fn contributions(&self, out: &mut Vec<(Playing, f32)>) {
        out.clear();
        let w = self.fade.as_ref().map_or(0.0, |f| (f.elapsed / f.seconds).clamp(0.0, 1.0));
        match &self.src {
            Source::State(p) => out.push((*p, 1.0 - w)),
            Source::Frozen(v) => out.extend(v.iter().map(|(p, fw)| (*p, fw * (1.0 - w)))),
        }
        if let Some(f) = &self.fade {
            out.push((f.to, w));
        }
        out.retain(|c| c.1 > 0.0);
    }

    /// The states whose time advances: the source (unless frozen) and the fade's destination.
    pub fn advancing(&self) -> impl Iterator<Item = usize> + '_ {
        let src = match &self.src {
            Source::State(p) => Some(p.state),
            Source::Frozen(_) => None,
        };
        src.into_iter().chain(self.fade.as_ref().map(|f| f.to.state))
    }

    /// Advances every playing state by `rate(state) * dt` normalized and the fade by `dt`.
    /// Returns each advanced state's (before, after) times.
    pub fn advance(&mut self, dt: f32, rate: &dyn Fn(usize) -> f32) -> Vec<(usize, f32, f32)> {
        let mut moved = Vec::with_capacity(2);
        let mut step = |p: &mut Playing| {
            let before = p.time;
            p.time += rate(p.state) * dt;
            moved.push((p.state, before, p.time));
        };
        if let Source::State(p) = &mut self.src {
            step(p);
        }
        if let Some(f) = &mut self.fade {
            step(&mut f.to);
            f.elapsed += dt;
        }
        if let Some(f) = self.fade.take_if(|f| f.elapsed >= f.seconds) {
            self.src = Source::State(f.to);
        }
        moved
    }

    /// Starts a cross-fade to `to` over `seconds`; zero jumps. An ongoing fade is frozen as the
    /// new source.
    pub fn start(&mut self, to: Playing, seconds: f32, rule: Option<(i32, bool, usize, usize)>) {
        if seconds <= 0.0 {
            self.src = Source::State(to);
            self.fade = None;
            return;
        }
        if self.fade.is_some() {
            let mut held = Vec::new();
            self.contributions(&mut held);
            self.src = Source::Frozen(held);
        }
        self.fade = Some(Fade {
            to,
            elapsed: 0.0,
            seconds,
            rule: rule.map(|(interruption, ordered, from, index)| Rule { interruption, ordered, from, index }),
        });
    }

    /// The first transition allowed to fire now: any-state ones first, then the current
    /// state's (or, mid-fade, the lists its interruption source names). `(source state, index)`
    /// with `usize::MAX` for any-state.
    pub fn pick(&self, g: &Graph, layer: usize, params: &Params, times: &Times<'_>) -> Option<(usize, usize)> {
        let sm = &g.layers[layer].machine;
        let current = self.target().map(|p| p.state);
        for (i, t) in sm.any_state_transitions.iter().enumerate() {
            let to_self = Some(t.destination as usize) == current;
            // Gotcha: any-state transitions have no source time; exit times read the target's.
            let tm = current.and_then(times);
            if (!to_self || t.can_transition_to_self) && fires(t, params, tm) {
                return Some((usize::MAX, i));
            }
        }
        let lists: Vec<(usize, Option<usize>)> = match (&self.fade, &self.src) {
            (None, Source::State(p)) => vec![(p.state, None)],
            (None, Source::Frozen(_)) => vec![],
            (Some(f), src) => {
                let src = match src {
                    Source::State(p) => Some(p.state),
                    Source::Frozen(_) => None,
                };
                let r = f.rule;
                let limit = |s: usize| r.filter(|r| r.ordered && r.from == s).map(|r| r.index);
                let s = src.map(|s| (s, limit(s)));
                let d = Some((f.to.state, None));
                match r.map_or(0, |r| r.interruption) {
                    1 => vec![s],
                    2 => vec![d],
                    3 => vec![s, d],
                    4 => vec![d, s],
                    _ => vec![],
                }
                .into_iter()
                .flatten()
                .collect()
            }
        };
        for (state, limit) in lists {
            let ts = &sm.states.get(state)?.transitions;
            let n = limit.unwrap_or(ts.len()).min(ts.len());
            if let Some(i) = ts[..n].iter().position(|t| fires(t, params, times(state))) {
                return Some((state, i));
            }
        }
        None
    }
}

/// Conditions hold and, with an exit time, it was crossed in `times` (before, after).
fn fires(t: &Transition, params: &Params, times: Option<(f32, f32)>) -> bool {
    if !t.has_exit_time && t.conditions.is_empty() {
        return false;
    }
    let exit_ok = !t.has_exit_time || times.is_some_and(|(a, b)| crossed(a, b, t.exit_time));
    exit_ok && t.conditions.iter().all(|c| params.holds(c))
}

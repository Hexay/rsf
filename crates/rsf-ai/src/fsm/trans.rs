//! `FSMTransitionBase` and the generic guards (`Trans_And/Or`, `Trans_RandomChance`,
//! `Trans_ElapsedTime[Randomized]`, `Trans_Cooldown`, `Trans_Triggerable[_HitInfo]`,
//! `Trans_TriggeredWithin`, `Trans_Dead`, `Trans_AlwaysValid`, `FSMSlowTransitionBase`). The rest
//! read the world: [`TransKind::Leaf`], answered by the host.

use super::{Fsm, Host, TransId};

pub struct Trans<L, P> {
    pub inverted: bool,
    pub kind: TransKind<L, P>,
}

/// The composites' forwarding (`Trans_Composite`) is [`Fsm::trans_enter`] and siblings.
/// port: Rust.Ai.Gen2.Trans_Composite.OnStateEnter
/// port: Rust.Ai.Gen2.Trans_Composite.OnStateExit
/// port: Rust.Ai.Gen2.Trans_Composite.OnTransitionTaken
/// port: Rust.Ai.Gen2.Trans_Composite.OnTransitionConfirmed
/// port: Rust.Ai.Gen2.Trans_Composite.Init
/// port: Rust.Ai.Gen2.Trans_Composite.Add
pub enum TransKind<L, P> {
    /// port: Rust.Ai.Gen2.Trans_And.EvaluateInternal
    And(Vec<TransId>),
    /// port: Rust.Ai.Gen2.Trans_Or.EvaluateInternal
    Or(Vec<TransId>),
    /// port: Rust.Ai.Gen2.Trans_RandomChance.EvaluateInternal
    /// port: Rust.Ai.Gen2.Trans_RandomChance.OnStateEnter
    /// port: Rust.Ai.Gen2.Trans_RandomChance.OnStateExit
    RandomChance { chance: f32, triggered: bool },
    /// port: Rust.Ai.Gen2.Trans_ElapsedTime.EvaluateInternal
    /// port: Rust.Ai.Gen2.Trans_ElapsedTime.OnStateEnter
    ElapsedTime { duration: f64, start: f64 },
    /// port: Rust.Ai.Gen2.Trans_ElapsedTimeRandomized.OnStateEnter
    ElapsedTimeRandomized { min: f64, max: f64, duration: f64, start: f64 },
    /// port: Rust.Ai.Gen2.Trans_Cooldown.EvaluateInternal
    /// port: Rust.Ai.Gen2.Trans_Cooldown.OnTransitionTaken
    /// port: Rust.Ai.Gen2.Trans_Cooldown.OnTransitionConfirmed
    Cooldown { cooldown: f32, only_when_started: bool, last: Option<f64> },
    /// port: Rust.Ai.Gen2.Trans_Triggerable.EvaluateInternal
    /// port: Rust.Ai.Gen2.Trans_Triggerable.OnStateEnter
    /// port: Rust.Ai.Gen2.Trans_Triggerable.OnStateExit
    /// port: Rust.Ai.Gen2.Trans_Triggerable.get_Triggered
    /// port: Rust.Ai.Gen2.Trans_Triggerable.set_Triggered
    Triggerable { triggered: bool, param: Option<P> },
    /// port: Rust.Ai.Gen2.Trans_TriggeredWithin.EvaluateInternal
    /// port: Rust.Ai.Gen2.Trans_TriggeredWithin.OnStateEnter
    /// port: Rust.Ai.Gen2.Trans_TriggeredWithin.OnStateExit
    TriggeredWithin { window: f32, last: Option<f64> },
    /// port: Rust.Ai.Gen2.Trans_Dead.EvaluateInternal
    Dead,
    /// port: Rust.Ai.Gen2.Trans_AlwaysValid.EvaluateInternal
    AlwaysValid,
    Leaf(L),
    /// `FSMSlowTransitionBase`: the leaf's result held for 1 s of `Time.timeAsDouble`.
    Slow { leaf: L, cached: bool, last: Option<f64> },
}

/// `FSMSlowTransitionBase.cacheLifeTime`.
const SLOW_CACHE: f64 = 1.0;

impl<L, P> TransKind<L, P> {
    /// The class whose `EvaluateInternal` runs (a subclass without its own reports its base's).
    pub fn class<H: Host<Leaf = L>>(&self) -> &'static str {
        match self {
            Self::And(_) => "Rust.Ai.Gen2.Trans_And",
            Self::Or(_) => "Rust.Ai.Gen2.Trans_Or",
            Self::RandomChance { .. } => "Rust.Ai.Gen2.Trans_RandomChance",
            Self::ElapsedTime { .. } | Self::ElapsedTimeRandomized { .. } => "Rust.Ai.Gen2.Trans_ElapsedTime",
            Self::Cooldown { .. } => "Rust.Ai.Gen2.Trans_Cooldown",
            Self::Triggerable { .. } => "Rust.Ai.Gen2.Trans_Triggerable",
            Self::TriggeredWithin { .. } => "Rust.Ai.Gen2.Trans_TriggeredWithin",
            Self::Dead => "Rust.Ai.Gen2.Trans_Dead",
            Self::AlwaysValid => "Rust.Ai.Gen2.Trans_AlwaysValid",
            Self::Leaf(l) => H::leaf_class(l),
            Self::Slow { .. } => "Rust.Ai.Gen2.FSMSlowTransitionBase",
        }
    }
}

impl<H: Host> Fsm<H> {
    fn parts(&self, t: TransId) -> Option<Vec<TransId>> {
        match &self.trans[t.0 as usize].kind {
            TransKind::And(v) | TransKind::Or(v) => Some(v.clone()),
            _ => None,
        }
    }

    /// The `Trans_Cooldown`s that taking `t` spends (a composite forwards to every part).
    pub fn cooldowns(&self, t: TransId) -> Vec<TransId> {
        match self.parts(t) {
            Some(v) => v.into_iter().flat_map(|p| self.cooldowns(p)).collect(),
            None if matches!(self.trans[t.0 as usize].kind, TransKind::Cooldown { .. }) => vec![t],
            None => Vec::new(),
        }
    }

    /// port: Rust.Ai.Gen2.FSMTransitionBase.Evaluate
    /// port: Rust.Ai.Gen2.FSMSlowTransitionBase.EvaluateInternal
    /// (`Init(owner)` only sets `Owner`: ours has none to set.)
    pub fn evaluate(&mut self, host: &mut H, t: TransId, payload: &mut H::Payload) -> bool {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.FSMTransitionBase.Evaluate");
        let now = host.now();
        host.eval_begin(self.trans[t.0 as usize].kind.class::<H>());
        let inner = match &mut self.trans[t.0 as usize].kind {
            TransKind::And(v) => {
                let v = v.clone();
                v.iter().all(|&p| self.evaluate(host, p, payload))
            }
            TransKind::Or(v) => {
                let v = v.clone();
                v.iter().any(|&p| self.evaluate(host, p, payload))
            }
            TransKind::RandomChance { triggered, .. } => *triggered,
            TransKind::ElapsedTime { duration, start } | TransKind::ElapsedTimeRandomized { duration, start, .. } => {
                now >= *start + *duration
            }
            TransKind::Cooldown { cooldown, last, .. } => last.is_none_or(|l| now - l >= f64::from(*cooldown)),
            TransKind::Triggerable { triggered, param } => {
                if *triggered && let Some(p) = param.take() {
                    *payload = p;
                }
                *triggered
            }
            TransKind::TriggeredWithin { window, last } => last.is_some_and(|l| now - l <= f64::from(*window)),
            TransKind::Dead | TransKind::AlwaysValid => true,
            TransKind::Leaf(l) => host.eval(l, payload),
            TransKind::Slow { leaf, cached, last } => {
                if last.is_none_or(|l| now - l > SLOW_CACHE) {
                    *cached = host.eval(leaf, payload);
                    *last = Some(now);
                }
                *cached
            }
        };
        host.eval_end(inner);
        inner != self.trans[t.0 as usize].inverted
    }

    /// port: Rust.Ai.Gen2.FSMTransitionBase.OnStateEnter
    /// Composites forward in add order.
    pub fn trans_enter(&mut self, host: &mut H, t: TransId) {
        if let Some(v) = self.parts(t) {
            return v.iter().for_each(|&p| self.trans_enter(host, p));
        }
        rsf_vectors::cover::hit("Rust.Ai.Gen2.FSMTransitionBase.OnStateEnter");
        let now = host.now();
        match &mut self.trans[t.0 as usize].kind {
            TransKind::RandomChance { chance, triggered } => {
                *triggered = host.value("Rust.Ai.Gen2.Trans_RandomChance.OnStateEnter") <= *chance;
            }
            TransKind::ElapsedTime { start, .. } => *start = now,
            TransKind::ElapsedTimeRandomized { min, max, duration, start } => {
                let r = host.value("Rust.Ai.Gen2.Trans_ElapsedTimeRandomized.OnStateEnter");
                *duration = *min + f64::from(r) * (*max - *min);
                *start = now;
            }
            TransKind::Triggerable { triggered, .. } => *triggered = false,
            TransKind::TriggeredWithin { last, .. } => *last = None,
            TransKind::Leaf(l) | TransKind::Slow { leaf: l, .. } => host.leaf_enter(l),
            _ => {}
        }
    }

    /// port: Rust.Ai.Gen2.FSMTransitionBase.OnStateExit
    pub fn trans_exit(&mut self, host: &mut H, t: TransId) {
        if let Some(v) = self.parts(t) {
            return v.iter().for_each(|&p| self.trans_exit(host, p));
        }
        rsf_vectors::cover::hit("Rust.Ai.Gen2.FSMTransitionBase.OnStateExit");
        match &mut self.trans[t.0 as usize].kind {
            TransKind::RandomChance { triggered, .. } | TransKind::Triggerable { triggered, .. } => *triggered = false,
            TransKind::TriggeredWithin { last, .. } => *last = None,
            TransKind::Leaf(l) | TransKind::Slow { leaf: l, .. } => host.leaf_exit(l),
            _ => {}
        }
    }

    /// port: Rust.Ai.Gen2.FSMTransitionBase.OnTransitionTaken
    pub fn trans_taken(&mut self, host: &mut H, t: TransId) {
        if let Some(v) = self.parts(t) {
            return v.iter().for_each(|&p| self.trans_taken(host, p));
        }
        rsf_vectors::cover::hit("Rust.Ai.Gen2.FSMTransitionBase.OnTransitionTaken");
        let now = host.now();
        let from = self.current.map(|s| self.states[s.0 as usize].name.as_str());
        match &mut self.trans[t.0 as usize].kind {
            TransKind::Cooldown { only_when_started: false, last, .. } => *last = Some(now),
            TransKind::Leaf(l) | TransKind::Slow { leaf: l, .. } => host.leaf_taken(l),
            TransKind::Dead => host.dead_taken(from.unwrap_or_default()),
            _ => {}
        }
    }

    /// port: Rust.Ai.Gen2.FSMTransitionBase.OnTransitionConfirmed
    pub fn trans_confirmed(&mut self, host: &mut H, t: TransId) {
        if let Some(v) = self.parts(t) {
            return v.iter().for_each(|&p| self.trans_confirmed(host, p));
        }
        rsf_vectors::cover::hit("Rust.Ai.Gen2.FSMTransitionBase.OnTransitionConfirmed");
        let now = host.now();
        match &mut self.trans[t.0 as usize].kind {
            TransKind::Cooldown { only_when_started: true, last, .. } => *last = Some(now),
            TransKind::Leaf(l) | TransKind::Slow { leaf: l, .. } => host.leaf_confirmed(l),
            _ => {}
        }
    }

    /// port: Rust.Ai.Gen2.Trans_Triggerable.Trigger()
    /// port: Rust.Ai.Gen2.Trans_Triggerable.Trigger(FSMPayload)
    /// port: Rust.Ai.Gen2.Trans_TriggeredWithin.Trigger
    /// port: Rust.Ai.Gen2.Trans_Triggerable_HitInfo.Trigger
    /// `Trigger([payload])`; the HitInfo overload passes `Some(payload)` even for a null hit
    /// (`Trigger(default)` sets `Parameter`).
    pub fn trigger(&mut self, now: f64, t: TransId, payload: Option<H::Payload>) {
        match &mut self.trans[t.0 as usize].kind {
            TransKind::Triggerable { triggered, param } => {
                if payload.is_some() {
                    *param = payload;
                }
                *triggered = true;
            }
            TransKind::TriggeredWithin { last, .. } => *last = Some(now),
            _ => {}
        }
    }
}

impl<H: Host> Fsm<H> {
    /// Transition `t` as a guard expression of vanilla class names (`And(ElapsedTime,!TargetInRange)`).
    pub fn describe(&self, t: TransId) -> String {
        let tr = &self.trans[t.0 as usize];
        let list = |ts: &[TransId]| ts.iter().map(|&c| self.describe(c)).collect::<Vec<_>>().join(",");
        let body = match &tr.kind {
            TransKind::And(ts) => format!("And({})", list(ts)),
            TransKind::Or(ts) => format!("Or({})", list(ts)),
            TransKind::RandomChance { .. } => "RandomChance".into(),
            TransKind::ElapsedTime { .. } => "ElapsedTime".into(),
            TransKind::ElapsedTimeRandomized { .. } => "ElapsedTimeRandomized".into(),
            TransKind::Cooldown { .. } => "Cooldown".into(),
            TransKind::Triggerable { .. } => format!("Triggerable#{}", t.0),
            TransKind::TriggeredWithin { .. } => "TriggeredWithin".into(),
            TransKind::Dead => "Dead".into(),
            TransKind::AlwaysValid => "AlwaysValid".into(),
            TransKind::Leaf(l) | TransKind::Slow { leaf: l, .. } => H::leaf_class(l).replace("Trans_", ""),
        };
        format!("{}{body}", if tr.inverted { "!" } else { "" })
    }
}

/// port: Rust.Ai.Gen2.FSMTransitionBase.GetName
/// `class` = the type name (`GetGenericTypeName`, `Trans_` stripped).
pub fn trans_name(inverted: bool, class: &str) -> String {
    format!("{}{}", if inverted { "!" } else { "" }, class.replace("Trans_", ""))
}

/// port: Rust.Ai.Gen2.Trans_Dead.OnTransitionTaken
/// The `Debug.LogWarning` text; `grid` = `MapHelper.PositionToString(position)`.
pub fn dead_warning(from: &str, short_prefab: &str, position: [f32; 3], grid: &str) -> String {
    let [x, y, z] = position;
    format!("Transitioning to dead state from {from}: {short_prefab} suicided on AI failure at ({x:.2}, {y:.2}, {z:.2}) in {grid}")
}

//! The oracle host: runs the FSM against one animal's recorded stream, in order. Ported state
//! bodies and guards run ours (their engine leaves answered by [`RecEnv`]); the rest are answered
//! from the record and tallied. Fails at the first call ours makes that vanilla didn't, or with
//! another result.

use std::collections::HashMap;

use serde_json::Value;

use crate::animal::bodies::Bodies;
use super::env::RecEnv;
use super::state::EnvState;
use super::facts;
use super::record::{Rec, f32_hex, subtree_end, transparent};
use crate::animal::{Kind, Leaf};
use crate::fsm::{Host, Status};
use crate::math::{self, V3};
use crate::senses::Stance;

pub struct Script<'a> {
    pub recs: &'a [Rec],
    pub pos: usize,
    pub env: EnvState<'a>,
    pub bodies: Bodies,
    /// The current tick's record (its entry state: health, senses).
    pub tick: Option<&'a Rec>,
    /// The guard record `eval_begin` took last.
    guard: Option<usize>,
    /// Entities the life's CanTarget records saw: whether each is a non-NPC player.
    players: HashMap<u64, bool>,
    rets: Vec<bool>,
}

impl<'a> Script<'a> {
    pub fn new(recs: &'a [Rec]) -> Self {
        let players = recs.iter().filter(|r| r.f.ends_with(".CanTarget")).filter_map(facts::facts).map(|f| (f.id, f.non_npc_player())).collect();
        Self {
            recs,
            pos: 0,
            env: EnvState { dt: 0.03125, ..Default::default() },
            bodies: Bodies::default(),
            tick: None,
            guard: None,
            players,
            rets: Vec::new(),
        }
    }

    pub fn fail(&mut self, msg: String) {
        if self.env.err.is_none() {
            let at = self.recs.get(self.pos).map(|r| format!(" (next vanilla #{} {})", r.seq, r.f)).unwrap_or_default();
            self.env.err = Some(msg + &at);
        }
    }

    /// The next record when it is `f` (with `this.Name`/`newState.Name` = `name` when given); an
    /// opaque call's subtree is skipped (its port reads it through [`RecEnv`]). Returns its index.
    fn take(&mut self, f: impl Fn(&str) -> bool, what: &str, name: Option<(&str, &str)>) -> Option<usize> {
        if self.env.err.is_some() {
            return None;
        }
        let i = self.pos;
        let Some(r) = self.recs.get(i).filter(|r| f(&r.f)) else {
            self.fail(format!("ours called {what}"));
            return None;
        };
        if let Some((k, n)) = name
            && r.name(k) != Some(n)
        {
            self.fail(format!("ours called {what} on {n}, vanilla on {:?}", r.name(k)));
            return None;
        }
        self.pos = if transparent(&r.f) { i + 1 } else { subtree_end(self.recs, i) };
        Some(i)
    }

    /// A state call: ours when the body is ported, else vanilla's answer (tallied).
    fn state_call(&mut self, method: &'static str, name: &str, kind: Kind, dt: f32) -> Status {
        let Some(i) = self.take(|f| f.ends_with(method), method, Some(("this.Name", name))) else {
            return Status::NONE;
        };
        let recs = self.recs;
        let r = &recs[i];
        let mut env = RecEnv::new(self.recs, i, &mut self.env);
        let ours = self.bodies.run(&mut env, r, kind, name, method, dt);
        let theirs = Status(r.ret().and_then(Value::as_u64).unwrap_or(0) as u8);
        self.env.checked(&format!("body:{}", r.f));
        if method != ".OnStateExit" && ours != theirs {
            self.fail(format!("{} {name}: status {ours:?}, vanilla {theirs:?}", r.f));
        }
        if r.post_rng.is_some_and(|s| s != self.env.rng) {
            self.fail(format!("{} {name}: Random state differs", r.f));
        }
        if let Some(msg) = check_post(&self.bodies, &mut self.env, r, kind) {
            self.fail(format!("{} {name}: {msg}", r.f));
        }
        ours
    }

    /// The sense-reading guards, on vanilla's `CanTarget` facts (None: not ported).
    fn ported_guard(&mut self, leaf: &Leaf) -> Option<bool> {
        let tick = self.tick;
        if let (Leaf::IsNavmeshReady, Some(l)) = (leaf, &mut self.env.loco) {
            // `AI.move` on, the default navmesh built (loaded)
            return Some(l.agent.is_on_navmesh(&l.nav));
        }
        if let Leaf::IsHealthBelow { fraction } = *leaf {
            return Some(tick?.pre_f32("baseEntity.healthFraction")? < fraction);
        }
        if let Leaf::TargetInRange { range, offset } = *leaf {
            return self.target_in_range(range, offset);
        }
        if !matches!(leaf, Leaf::HasTarget | Leaf::IsAfraidOfTarget | Leaf::TargetIsInSafeZone | Leaf::IsTargetInWater) {
            return None;
        }
        let recs = self.recs;
        let g = self.guard?;
        let can = recs[g + 1..subtree_end(recs, g)].iter().find(|r| r.f.ends_with(".CanTarget"));
        let found = self.env.find_target(can);
        Some(match (leaf, found) {
            (_, None) => false,
            (Leaf::IsAfraidOfTarget, Some(f)) => self.env.senses.stance_toward(&f, self.env.now) == Stance::Fear,
            (Leaf::TargetIsInSafeZone, Some(f)) => f.in_safe_zone,
            (Leaf::IsTargetInWater, Some(f)) if f.non_npc_player() => return None,
            (Leaf::IsTargetInWater, Some(_)) => false,
            (_, Some(_)) => true,
        })
    }

    /// port: Rust.Ai.Gen2.Trans_TargetInRange.EvaluateInternal
    /// None (answered from the record) for captures without its inputs and for predicted players.
    fn target_in_range(&mut self, range: f32, offset: V3) -> Option<bool> {
        let (recs, tick, g) = (self.recs, self.tick?, self.guard?);
        let max_dy = recs[g].pre_f32("MaxHeightDifference")?;
        let predict = recs[g].pre_f32("TimeToPredict")?;
        let offset = recs[g].pre_v3("Offset").unwrap_or(offset);
        let mut owner = tick.pre_v3("baseEntity.transform.position")?;
        let q: Vec<f32> = tick.pre.get("baseEntity.transform.rotation")?.as_array()?.iter().filter_map(f32_hex).collect();
        let q: [f32; 4] = q.try_into().ok()?;
        let can = recs[g + 1..subtree_end(recs, g)].iter().find(|r| r.f.ends_with(".CanTarget"));
        let Some(t) = self.env.find_target(can) else { return Some(false) };
        if predict > 0.0 && t.non_npc_player() {
            return None;
        }
        if offset != [0.0; 3] {
            owner = math::add(owner, math::rotate(q, offset));
        }
        if max_dy > 0.0 && (t.position[1] - owner[1]).abs() > max_dy {
            return Some(false);
        }
        Some(math::distance(t.position, owner) <= range)
    }
}

/// Ours' state fields against vanilla's at the call's exit.
fn check_post(b: &Bodies, env: &mut EnvState, r: &Rec, kind: Kind) -> Option<String> {
    let name = r.name("this.Name")?;
    if matches!(kind, Kind::Idle | Kind::Sleep) {
        let l = &b.loops.iter().find(|l| l.0 == name)?.1;
        let theirs = r.post_f32("remaining")?;
        env.checked("montage remaining");
        if theirs.to_bits() != l.remaining.to_bits() {
            return Some(format!("remaining {}, vanilla {theirs}", l.remaining));
        }
    }
    None
}

impl Host for Script<'_> {
    type State = Kind;
    type Leaf = Leaf;
    type Payload = ();

    fn now(&self) -> f64 {
        self.env.now
    }

    fn value(&mut self, _site: &'static str) -> f32 {
        self.env.rng.value()
    }

    fn should_refresh_fast(&mut self) -> bool {
        let i = self.take(|f| f == "Rust.Ai.Gen2.SenseComponent.get_ShouldRefreshFast", "ShouldRefreshFast", None);
        let theirs = i.and_then(|i| self.recs[i].ret()?.as_bool()).unwrap_or(false);
        let near = self.tick.and_then(|t| t.pre.get("Senses.HasPlayerInVicinity")?.as_bool());
        let target_player = match self.env.senses.target {
            None => Some(false),
            Some(t) => self.players.get(&t).copied(),
        };
        let (Some(near), Some(tp)) = (near, target_player) else {
            self.env.answer("senses:ShouldRefreshFast");
            return theirs;
        };
        self.env.checked("senses:ShouldRefreshFast");
        self.env.senses.should_refresh_fast(near, tp)
    }

    fn enter(&mut self, name: &str, s: &mut Kind, _p: &()) -> Status {
        self.state_call(".OnStateEnter", name, *s, 0.0)
    }

    fn update(&mut self, name: &str, s: &mut Kind, dt: f32) -> Status {
        self.state_call(".OnStateUpdate", name, *s, dt)
    }

    fn exit(&mut self, name: &str, s: &mut Kind) {
        self.state_call(".OnStateExit", name, *s, 0.0);
    }

    fn eval(&mut self, leaf: &mut Leaf, _p: &mut ()) -> bool {
        let class = leaf.class();
        if class.ends_with("_Slow") {
            let want = format!("{class}.EvaluateAtInterval");
            let i = self.take(|f| f == want, &want, None);
            self.env.answer(&format!("guard:{class}"));
            return i.and_then(|i| self.recs[i].ret()?.as_bool()).unwrap_or(false);
        }
        if let Some(ours) = self.ported_guard(leaf) {
            self.env.checked(&format!("guard:{class}"));
            return ours;
        }
        self.env.answer(&format!("guard:{class}"));
        self.rets.last().copied().unwrap_or(false)
    }

    fn leaf_class(leaf: &Leaf) -> &'static str {
        leaf.class()
    }

    fn eval_begin(&mut self, class: &'static str) {
        let want = format!("{class}.EvaluateInternal");
        let i = self.take(|f| f == want, &want, None);
        self.guard = i;
        self.rets.push(i.and_then(|i| self.recs[i].ret()?.as_bool()).unwrap_or(false));
    }

    fn eval_end(&mut self, ret: bool) {
        let want = self.rets.pop().unwrap_or(ret);
        if ret != want {
            self.fail(format!("guard returned {ret}, vanilla {want}"));
        }
    }

    fn set_state_begin(&mut self, name: &str) {
        self.take(|f| f == "Rust.Ai.Gen2.FSMComponent.SetState", "SetState", Some(("newState.Name", name)));
    }
}

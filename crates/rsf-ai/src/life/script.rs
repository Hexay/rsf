//! The oracle host: answers the FSM from one animal's recorded stream, in order, and fails at the
//! first call the port makes that vanilla didn't (or with another result).

use serde_json::Value;

use super::record::Rec;
use crate::animal::{Kind, Leaf};
use crate::fsm::{Host, Status};
use crate::rng::UnityRandom;

pub struct Script<'a> {
    pub recs: &'a [Rec],
    pub pos: usize,
    pub now: f64,
    pub rng: UnityRandom,
    pub err: Option<String>,
    rets: Vec<bool>,
}

impl<'a> Script<'a> {
    pub fn new(recs: &'a [Rec]) -> Self {
        Self { recs, pos: 0, now: 0.0, rng: UnityRandom::default(), err: None, rets: Vec::new() }
    }

    pub fn fail(&mut self, msg: String) {
        if self.err.is_none() {
            let at = self.recs.get(self.pos).map(|r| format!(" (next vanilla #{} {})", r.seq, r.f)).unwrap_or_default();
            self.err = Some(msg + &at);
        }
    }

    /// The next record when it is `f` (with `this.Name`/`newState.Name` = `name` when given).
    fn take(&mut self, f: impl Fn(&str) -> bool, what: &str, name: Option<(&str, &str)>) -> Option<&'a Rec> {
        if self.err.is_some() {
            return None;
        }
        let r = self.recs.get(self.pos).filter(|r| f(&r.f));
        let Some(r) = r else {
            self.fail(format!("ours called {what}"));
            return None;
        };
        if let Some((k, n)) = name
            && r.name(k) != Some(n)
        {
            self.fail(format!("ours called {what} on {n}, vanilla on {:?}", r.name(k)));
            return None;
        }
        self.pos += 1;
        Some(r)
    }

    fn state_call(&mut self, method: &'static str, name: &str) -> Option<&'a Rec> {
        let r = self.take(|f| f.ends_with(method), method, Some(("this.Name", name)))?;
        if let Some(s) = r.post_rng {
            self.rng = s;
        }
        Some(r)
    }
}

fn status(v: Option<&Value>) -> Status {
    Status(v.and_then(Value::as_u64).unwrap_or(0) as u8)
}

impl Host for Script<'_> {
    type State = Kind;
    type Leaf = Leaf;
    type Payload = ();

    fn now(&self) -> f64 {
        self.now
    }

    fn value(&mut self, _site: &'static str) -> f32 {
        self.rng.value()
    }

    fn should_refresh_fast(&mut self) -> bool {
        let r = self.take(|f| f == "Rust.Ai.Gen2.SenseComponent.get_ShouldRefreshFast", "ShouldRefreshFast", None);
        r.and_then(|r| r.ret()?.as_bool()).unwrap_or(false)
    }

    fn enter(&mut self, name: &str, _s: &mut Kind, _p: &()) -> Status {
        status(self.state_call(".OnStateEnter", name).and_then(Rec::ret))
    }

    fn update(&mut self, name: &str, _s: &mut Kind, _dt: f32) -> Status {
        status(self.state_call(".OnStateUpdate", name).and_then(Rec::ret))
    }

    fn exit(&mut self, name: &str, _s: &mut Kind) {
        self.state_call(".OnStateExit", name);
    }

    fn eval(&mut self, leaf: &mut Leaf, _p: &mut ()) -> bool {
        let class = leaf.class();
        if class.ends_with("_Slow") {
            let want = format!("{class}.EvaluateAtInterval");
            let r = self.take(|f| f == want, &want, None);
            return r.and_then(|r| r.ret()?.as_bool()).unwrap_or(false);
        }
        self.rets.last().copied().unwrap_or(false)
    }

    fn leaf_class(leaf: &Leaf) -> &'static str {
        leaf.class()
    }

    fn eval_begin(&mut self, class: &'static str) {
        let want = format!("{class}.EvaluateInternal");
        let r = self.take(|f| f == want, &want, None);
        self.rets.push(r.and_then(|r| r.ret()?.as_bool()).unwrap_or(false));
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

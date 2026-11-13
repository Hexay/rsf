//! The harness's host: clock and Random from the vector, entity facts from `pre`'s nodes, every
//! engine leaf answered from the recorded direct callees in call order (traced with our args). A
//! leaf the record lacks panics with [`UNRECORDED`]: the vector is skipped, not failed.

use std::collections::{HashMap, HashSet};

use rsf_ai::math::V3;
use rsf_ai::rng::UnityRandom;
use rsf_vectors::{Trace, Vector};
use serde_json::Value;

use super::value::{v3, v3_val, Points};

pub const UNRECORDED: &str = "leaf not recorded: ";

pub struct Oracle<'a> {
    pub v: &'a Vector,
    used: HashMap<&'static str, usize>,
    pub trace: Trace,
    pub rng: UnityRandom,
    pub owner: u64,
    pub points: Points,
    /// The owner is a `ScarecrowNPC` (its `IAIAttack` names).
    pub scarecrow: bool,
    /// Owner fields the port writes: `flags`, `Brain.Navigator.StoppingDistance`.
    pub flags: i64,
    pub stopping: f32,
}

impl<'a> Oracle<'a> {
    pub fn new(v: &'a Vector, probed: &HashSet<String>, owner: u64) -> Self {
        let s = v.pre.rng.unwrap_or_default();
        let rng = UnityRandom { s: [s[0] as u32, s[1] as u32, s[2] as u32, s[3] as u32] };
        let node = v.pre.node(owner);
        let scarecrow = node.is_some_and(|n| n.ty == "ScarecrowNPC");
        let field = |k: &str| node.and_then(|n| n.v.get(k));
        let flags = field("flags").and_then(Value::as_i64).unwrap_or(0);
        let stopping = field("Brain.Navigator.StoppingDistance").and_then(rsf_vectors::format::f32_of).unwrap_or(0.0);
        let points = Points::default();
        Self { v, used: HashMap::new(), trace: Trace::new(probed), rng, owner, points, scarecrow, flags, stopping }
    }

    /// Whether the next unanswered recorded callee is `fname` (a gate the probe cannot read).
    pub fn next_is(&self, fname: &str) -> bool {
        let done: usize = self.used.values().sum();
        self.v.calls.get(done).is_some_and(|c| c.f == fname)
    }

    /// Argument `arg` of the next unanswered `fname` call.
    pub fn next_arg_v3(&self, fname: &str, arg: &str) -> Option<V3> {
        let n = self.used.get(fname).copied().unwrap_or(0);
        let c = self.v.calls.iter().filter(|c| c.f == fname).nth(n)?;
        c.args.get(arg).and_then(v3)
    }

    pub fn rng_state(&self) -> [i64; 4] {
        self.rng.s.map(i64::from)
    }

    /// A leaf: trace it with our args, answer its recorded return, resume Random after it.
    pub fn leaf(&mut self, fname: &'static str, ent: Option<u64>, args: &[(&str, Value)]) -> Value {
        self.trace.enter(fname, ent, args);
        let n = self.used.entry(fname).or_default();
        let Some(c) = self.v.calls.iter().filter(|c| c.f == fname).nth(*n) else {
            std::panic::panic_any(format!("{UNRECORDED}{fname}"));
        };
        *n += 1;
        let ret = c.ret.clone().unwrap_or(Value::Null);
        if let Some(r) = c.rng {
            self.rng.s = r.map(|x| x as u32);
        }
        self.trace.exit(c.ret.clone());
        ret
    }

    /// A void leaf on the owner.
    pub fn act(&mut self, fname: &'static str, args: &[(&str, Value)]) {
        let owner = self.owner;
        self.leaf(fname, Some(owner), args);
    }

    /// An entity first referenced during the call (a newly sensed target) is only in `post`'s graph.
    pub fn node(&self, id: u64) -> Option<&rsf_vectors::format::Node> {
        self.v.pre.node(id).or_else(|| self.v.post.node(id))
    }

    pub fn node_v(&self, id: u64, k: &str) -> Option<&Value> {
        self.node(id)?.v.get(k).filter(|x| !x.is_null())
    }

    pub fn this_v(&self, k: &str) -> Option<&Value> {
        self.node_v(self.owner, k)
    }

    pub fn position_of(&self, id: u64) -> Option<V3> {
        self.node_v(id, "transform.position").and_then(v3)
    }

    /// A returned point/zone object → handle.
    pub fn handle(&mut self, v: &Value) -> Option<u64> {
        self.points.intern(v)
    }

    pub fn pos_arg(p: V3) -> Value {
        v3_val(p)
    }

    pub fn f_arg(x: f32) -> Value {
        rsf_vectors::format::f32_val(x)
    }
}

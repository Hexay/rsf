//! Vanilla's probe records (tools/tap ProbeTap, `data/vector-probes/ai.toml`) as one animal's
//! call stream: its records in call order with the nested calls the FSM doesn't see removed.

use serde_json::{Map, Value};

use crate::rng::UnityRandom;

#[derive(Debug, Clone, Default)]
pub struct Rec {
    pub seq: u64,
    pub f: String,
    pub depth: i64,
    pub ent: Option<u64>,
    pub v: Map<String, Value>,
    pub pre_rng: Option<UnityRandom>,
    pub post_rng: Option<UnityRandom>,
    /// `Time.time` at entry.
    pub time: Option<f32>,
    /// `Time.frameCount` at entry.
    pub frame: Option<u64>,
    /// `depth` counts the owner's own calls only ([`inherit_owners`]).
    pub local: bool,
    /// `this`'s node fields at entry / exit.
    pub pre: Map<String, Value>,
    /// Every node of the entry snapshot (`this` first, then entity args and graph nodes).
    pub nodes: Vec<Value>,
    pub post: Map<String, Value>,
    pub this_type: Option<String>,
    /// The probe's `statics` at entry.
    pub statics: Map<String, Value>,
}

fn rng(s: Option<&Value>) -> Option<UnityRandom> {
    let a = s?.get("rng")?.as_array()?;
    let mut w = [0u32; 4];
    for (i, x) in a.iter().take(4).enumerate() {
        w[i] = x.as_i64()? as u32;
    }
    Some(UnityRandom { s: w })
}

fn this_fields(s: Option<&Value>) -> Map<String, Value> {
    s.and_then(|s| s.get("nodes")?.as_array()?.first()?.get("v")?.as_object().cloned()).unwrap_or_default()
}

pub fn f32_hex(v: &Value) -> Option<f32> {
    let s = v.as_str()?.strip_prefix("0x")?;
    (s.len() == 8).then(|| u32::from_str_radix(s, 16).ok().map(f32::from_bits)).flatten()
}

pub fn f64_hex(v: &Value) -> Option<f64> {
    let s = v.as_str()?.strip_prefix("0x")?;
    (s.len() == 16).then(|| u64::from_str_radix(s, 16).ok().map(f64::from_bits)).flatten()
}

impl Rec {
    pub fn parse(line: &str) -> Option<Rec> {
        let j: Value = serde_json::from_str(line).ok()?;
        if j.get("skip").is_some() || j.get("capped").is_some() {
            return None;
        }
        let pre = j.get("pre");
        let clk = pre.and_then(|p| p.get("clk")?.as_array());
        let time = clk.and_then(|c| c.first().and_then(f32_hex));
        let frame = clk.and_then(|c| c.get(2)?.as_u64());
        Some(Rec {
            frame,
            local: j.get("local").is_some(),
            seq: j.get("seq")?.as_u64()?,
            f: j.get("fn")?.as_str()?.to_owned(),
            depth: j.get("depth")?.as_i64()?,
            ent: j.get("ent").and_then(Value::as_u64),
            v: j.get("v").and_then(Value::as_object).cloned().unwrap_or_default(),
            pre_rng: rng(pre),
            post_rng: rng(j.get("post")),
            time,
            this_type: pre.and_then(|p| p.get("nodes")?.as_array()?.first()?.get("type")?.as_str().map(str::to_owned)),
            pre: this_fields(pre),
            nodes: pre.and_then(|p| p.get("nodes")?.as_array().cloned()).unwrap_or_default(),
            post: this_fields(j.get("post")),
            statics: pre.and_then(|p| p.get("s")?.as_object().cloned()).unwrap_or_default(),
        })
    }

    pub fn ret(&self) -> Option<&Value> {
        self.v.get("ret")
    }

    pub fn name(&self, key: &str) -> Option<&str> {
        self.v.get(key).and_then(Value::as_str)
    }

    pub fn method(&self) -> &str {
        self.f.rsplit('.').next().unwrap_or("")
    }

    pub fn pre_nodes(&self) -> Option<&[Value]> {
        (!self.nodes.is_empty()).then_some(self.nodes.as_slice())
    }

    /// A field of `this` at entry.
    pub fn pre_f32(&self, k: &str) -> Option<f32> {
        self.pre.get(k).and_then(f32_hex)
    }

    pub fn post_f32(&self, k: &str) -> Option<f32> {
        self.post.get(k).and_then(f32_hex)
    }

    pub fn pre_v3(&self, k: &str) -> Option<[f32; 3]> {
        v3(self.pre.get(k)?)
    }

    pub fn v_v3(&self, k: &str) -> Option<[f32; 3]> {
        v3(self.v.get(k)?)
    }
}

pub fn v3(v: &Value) -> Option<[f32; 3]> {
    let a = v.as_array()?;
    Some([f32_hex(a.first()?)?, f32_hex(a.get(1)?)?, f32_hex(a.get(2)?)?])
}

/// Calls the FSM walks into (its own structure); every other call's subtree belongs to that
/// call (a state's body, a guard's sense queries) and is read only by its port.
pub fn transparent(f: &str) -> bool {
    matches!(
        f,
        "Rust.Ai.Gen2.FSMComponent.Tick"
            | "Rust.Ai.Gen2.FSMComponent.SetState"
            | "Rust.Ai.Gen2.BasicAnimalFsm.Hurt"
            | "Rust.Ai.Gen2.Trans_And.EvaluateInternal"
            | "Rust.Ai.Gen2.Trans_Or.EvaluateInternal"
            | "Rust.Ai.Gen2.FSMSlowTransitionBase.EvaluateInternal"
    )
}

/// Index past `s[i]`'s subtree.
pub fn subtree_end(s: &[Rec], i: usize) -> usize {
    let d = s[i].depth;
    i + 1 + s[i + 1..].iter().take_while(|x| x.depth > d).count()
}

/// Gives records without an owner (NavTap's) the owner of the call they nest in, and turns the
/// probe's global call depth into the depth among the owner's own calls (a bite's `Hurt` of its
/// target nests in the biter's `DoDamage`, not in the target's last tick). `recs` sorted by `seq`
/// (call order); records already `local` (ai-lives' output) are kept as they are.
pub fn inherit_owners(recs: &mut [Rec]) {
    // (global depth, owner, local depth)
    let mut open: Vec<(i64, Option<u64>, i64)> = Vec::new();
    for r in recs.iter_mut().filter(|r| !r.local) {
        while open.last().is_some_and(|o| o.0 >= r.depth) {
            open.pop();
        }
        if r.ent.is_none() {
            r.ent = open.last().and_then(|o| o.1);
        }
        let local = open.iter().rev().find(|o| o.1 == r.ent).map_or(0, |o| o.2 + 1);
        open.push((r.depth, r.ent, local));
        r.depth = local;
        r.local = true;
    }
}

/// One entity's stream (records already sorted by `seq` = call order).
pub fn stream(recs: impl IntoIterator<Item = Rec>) -> Vec<Rec> {
    // checked through nextRefreshTime, not as a call
    recs.into_iter().filter(|r| r.f != "Rust.Ai.Gen2.FSMComponent.ForceTickOnTheNextUpdate").collect()
}

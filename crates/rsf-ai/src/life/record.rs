//! Vanilla's probe records (tools/tap ProbeTap, `data/vector-probes/ai.toml`) as one animal's
//! call stream: its records in call order with the nested calls the FSM doesn't see removed.

use serde_json::{Map, Value};

use crate::rng::UnityRandom;

#[derive(Debug, Clone)]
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
    /// `this`'s node fields at entry / exit.
    pub pre: Map<String, Value>,
    pub post: Map<String, Value>,
    pub this_type: Option<String>,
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
        let time = pre.and_then(|p| p.get("clk")?.as_array()?.first().and_then(f32_hex));
        Some(Rec {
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
            post: this_fields(j.get("post")),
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
}

/// Calls whose nested records stay in the stream (the FSM's own structure); every other kept
/// record hides what it calls (a state's internals, a guard's sense queries).
fn transparent(f: &str) -> bool {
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

/// One entity's stream (records already sorted by `seq` = call order), opaque calls' subtrees cut.
pub fn stream(recs: impl IntoIterator<Item = Rec>) -> Vec<Rec> {
    let mut out = Vec::new();
    let mut cut: Option<i64> = None;
    for r in recs {
        if let Some(d) = cut {
            if r.depth > d {
                continue;
            }
            cut = None;
        }
        // checked through nextRefreshTime, not as a call
        if r.f == "Rust.Ai.Gen2.FSMComponent.ForceTickOnTheNextUpdate" {
            continue;
        }
        if !transparent(&r.f) {
            cut = Some(r.depth);
        }
        out.push(r);
    }
    out
}

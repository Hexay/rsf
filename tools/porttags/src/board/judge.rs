//! Each fn's state from its vectors' records, per side, and the body that runs (passing.rs's rule: the hand port
//! when any harness could call it, else the emitted body).

use std::collections::{BTreeMap, BTreeSet};

use rsf_vectors::evidence::{Returns, returns};
use serde_json::{Value, json};

use super::load::{Out, Rec, Run, Side, fn_of};

/// Worst first: what several vector names of one census method add up to is the smallest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum State {
    Fails,
    Unknown,
    Unbuilt,
    CantRun,
    Partly,
    Weak,
    /// Weak because the harness couldn't see effects vanilla recorded.
    Unchecked,
    OneOutcome,
    Verified,
}

/// How rsf_vectors::board's weak reason starts for a pass with effects the harness can't see.
const UNCHECKED: &str = "effects unchecked: ";

impl State {
    pub const ALL: [State; 9] = [State::Verified, State::OneOutcome, State::Unchecked, State::Weak, State::Partly, State::CantRun, State::Unbuilt, State::Fails, State::Unknown];

    pub fn name(self) -> &'static str {
        match self {
            State::Fails => "fails",
            State::Unknown => "unknown",
            State::Unbuilt => "differs, bench incomplete",
            State::CantRun => "can't run",
            State::Partly => "passes, part can't run",
            State::Weak => "weak: proves nothing",
            State::Unchecked => "weak: effects unchecked",
            State::OneOutcome => "weak: one outcome",
            State::Verified => "verified",
        }
    }
}

/// One vector of a cause.
#[derive(Debug, Clone)]
pub struct Case {
    pub key: String,
    pub src: String,
    pub leg: String,
    pub text: String,
}

#[derive(Debug, Clone)]
pub struct Judged {
    pub state: State,
    pub side: &'static str,
    pub vectors: usize,
    pub pass: usize,
    /// Why it isn't verified; for `Weak`, what its passes lack.
    pub causes: BTreeMap<String, Vec<Case>>,
}

impl Judged {
    pub fn json(&self) -> Value {
        let causes: BTreeMap<&String, usize> = self.causes.iter().map(|(c, v)| (c, v.len())).collect();
        json!({ "state": self.state.name(), "side": self.side, "vectors": self.vectors, "pass": self.pass, "causes": causes })
    }
}

/// Every fn with a vector, on one side.
pub fn side(run: &Run, s: &Side, name: &'static str) -> BTreeMap<String, Judged> {
    let mut by: BTreeMap<&str, Vec<&String>> = BTreeMap::new();
    for k in run.files.keys() {
        by.entry(fn_of(k)).or_default().push(k);
    }
    by.into_iter().map(|(f, keys)| (f.to_owned(), one(run, s, name, &keys))).collect()
}

fn one(run: &Run, s: &Side, name: &'static str, keys: &[&String]) -> Judged {
    let mut j = Judged { state: State::Verified, side: name, vectors: 0, pass: 0, causes: BTreeMap::new() };
    let (mut proving, mut rets, mut seen) = (0, Vec::new(), [false; 7]);
    let whole = s.missing.is_empty();
    let mut weak: BTreeMap<String, Vec<Case>> = BTreeMap::new();
    for &k in keys {
        let total = run.files[k];
        j.vectors += total;
        let recs = s.recs.get(k);
        for (src, r) in recs.into_iter().flatten() {
            // a leg that didn't report could hold the body this one lacks
            let (out, cause) = match r.out {
                Out::NoBody | Out::Skip if !whole => (Out::Unknown, "a harness didn't finish".to_owned()),
                o => (o, r.cause.clone()),
            };
            seen[out as usize] = true;
            if out == Out::Untrusted {
                weak.entry(cause).or_default().push(case(k, src, r));
                continue;
            }
            if out != Out::Pass {
                j.causes.entry(cause).or_default().push(case(k, src, r));
                continue;
            }
            j.pass += 1;
            rets.push(&r.ret);
            if r.paired > 0 {
                proving += 1;
            } else {
                weak.entry(r.weak.clone()).or_default().push(case(k, src, r));
            }
        }
        let rest = total.saturating_sub(recs.map_or(0, BTreeMap::len));
        if rest > 0 {
            let (out, cause) = if whole { (Out::NoBody, "no harness has a body") } else { (Out::Unknown, "a harness didn't finish") };
            seen[out as usize] = true;
            let none = Case { key: k.clone(), src: "*".into(), leg: String::new(), text: String::new() };
            j.causes.entry(cause.into()).or_default().extend(std::iter::repeat_n(none, rest));
        }
    }
    let has = |o: Out| seen[o as usize];
    j.state = if has(Out::Fail) {
        State::Fails
    } else if has(Out::Unknown) || j.vectors == 0 {
        State::Unknown
    } else if has(Out::Unbuilt) {
        State::Unbuilt
    } else if !has(Out::Pass) && (has(Out::Skip) || has(Out::NoBody)) {
        State::CantRun
    } else if has(Out::Skip) || has(Out::NoBody) {
        State::Partly
    } else if proving == 0 {
        j.causes = weak;
        if j.causes.keys().any(|c| c.starts_with(UNCHECKED)) { State::Unchecked } else { State::Weak }
    } else if returns(keys.first().map_or("", |k| fn_of(k)), rets) == Returns::One {
        State::OneOutcome
    } else {
        State::Verified
    };
    j
}

fn case(k: &str, src: &str, r: &Rec) -> Case {
    Case { key: k.to_owned(), src: src.to_owned(), leg: r.leg.clone(), text: r.text.clone() }
}

/// Fns some harness of the side could call a body for.
fn called(s: &Side) -> BTreeSet<&str> {
    s.recs.iter().filter(|(_, r)| r.values().any(|r| r.out != Out::NoBody)).map(|(k, _)| fn_of(k)).collect()
}

/// The judged body that runs, per fn.
pub fn best(run: &Run, hand: &BTreeMap<String, Judged>, emit: &BTreeMap<String, Judged>) -> BTreeMap<String, Judged> {
    let (h_called, e_called) = (called(&run.hand), called(&run.emit));
    let pick = |f: &String, h: &Judged| {
        let stands_in = h.state != State::Unknown && !h_called.contains(f.as_str()) && e_called.contains(f.as_str());
        if stands_in { emit[f].clone() } else { h.clone() }
    };
    if run.hand.legs == 0 {
        return emit.clone();
    }
    hand.iter().map(|(f, h)| (f.clone(), pick(f, h))).collect()
}

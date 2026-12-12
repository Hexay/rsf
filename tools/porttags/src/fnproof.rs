//! The vector proof of a fn-local diff (`porttags fnlocal --status`, docs/net/VECTOR-LINE.md § What counts as
//! fn-local): each changed port fn passes its vectors, or passes strictly more than the baseline without new
//! skips or fail-unmodelled (its fails are known.txt lines, else the vector test failed); a caller whose changed
//! lines only call changed port fns rides on theirs.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::vectors::MIN_PASS;

#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Counts {
    pub pass: u64,
    pub fail: u64,
    pub skip: u64,
    pub fu: u64,
}

pub fn load(path: &str) -> Result<BTreeMap<String, Counts>, String> {
    let v: Value = serde_json::from_str(&std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?).map_err(|e| format!("{path}: {e}"))?;
    let n = |c: &Value, k: &str| c.get(k).and_then(Value::as_u64).unwrap_or(0);
    Ok(v.as_object()
        .into_iter()
        .flatten()
        .map(|(f, c)| (f.clone(), Counts { pass: n(c, "pass"), fail: n(c, "fail"), skip: n(c, "skip"), fu: n(c, "fail_unmodelled") }))
        .collect())
}

/// How a changed fn is proven, or why not.
#[derive(Debug, PartialEq)]
pub enum Proof {
    Pass(u64),
    Improved(u64, u64),
    Caller,
    No(String),
}

impl std::fmt::Display for Proof {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Proof::Pass(n) => write!(f, "pass {n}"),
            Proof::Improved(a, b) => write!(f, "improved {a}->{b}"),
            Proof::Caller => write!(f, "caller"),
            Proof::No(why) => write!(f, "{why}"),
        }
    }
}

pub fn judge(c: Option<Counts>, base: Option<Counts>) -> Proof {
    let Some(c) = c else { return Proof::No("no vectors".into()) };
    if c.pass >= MIN_PASS as u64 && c.fail + c.skip + c.fu == 0 {
        return Proof::Pass(c.pass);
    }
    match base {
        Some(b) if c.pass > b.pass && c.skip <= b.skip && c.fu <= b.fu => Proof::Improved(b.pass, c.pass),
        Some(b) => Proof::No(format!("pass {} (baseline {}), fail {} skip {} fail-unmodelled {}: neither passing nor strictly better", c.pass, b.pass, c.fail, c.skip, c.fu)),
        None => Proof::No(format!("pass {} fail {} skip {} fail-unmodelled {}, no baseline to improve on", c.pass, c.fail, c.skip, c.fu)),
    }
}

/// A changed line that only calls one of `callees` (by fn ident), or only closes or opens a block.
pub fn call_only(line: &str, callees: &BTreeSet<&str>) -> bool {
    let t = line.trim();
    if t.chars().all(|c| matches!(c, '{' | '}' | '(' | ')' | ';' | ',' | ' ')) {
        return true;
    }
    callees.iter().any(|g| {
        t.match_indices(&format!("{g}(")).any(|(i, _)| t[..i].chars().next_back().is_none_or(|c| !(c.is_ascii_alphanumeric() || c == '_')))
    })
}

/// Each changed tag's proof. `touched` = tag → (fn ident, its changed code lines).
pub fn prove(
    touched: &BTreeMap<String, (String, Vec<String>)>,
    status: &BTreeMap<String, Counts>,
    base: &BTreeMap<String, Counts>,
) -> BTreeMap<String, Proof> {
    let mut out: BTreeMap<String, Proof> = touched.keys().map(|t| (t.clone(), judge(status.get(t).copied(), base.get(t).copied()))).collect();
    let proven: BTreeMap<&str, &str> = touched
        .iter()
        .filter(|(t, _)| !matches!(out[*t], Proof::No(_)))
        .map(|(t, (ident, _))| (t.as_str(), ident.as_str()))
        .collect();
    for (t, (_, lines)) in touched {
        if !matches!(out[t], Proof::No(_)) {
            continue;
        }
        let callees: BTreeSet<&str> = proven.iter().filter(|(g, _)| **g != t.as_str()).map(|(_, i)| *i).collect();
        let calls = lines.iter().any(|l| callees.iter().any(|g| l.contains(&format!("{g}("))));
        if calls && lines.iter().all(|l| call_only(l, &callees)) {
            out.insert(t.clone(), Proof::Caller);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn c(pass: u64, fail: u64, skip: u64, fu: u64) -> Counts {
        Counts { pass, fail, skip, fu }
    }

    #[test]
    fn judge_rules() {
        assert_eq!(judge(Some(c(3, 0, 0, 0)), None), Proof::Pass(3));
        assert!(matches!(judge(Some(c(1, 0, 0, 0)), None), Proof::No(_)), "one pass is thin");
        assert_eq!(judge(Some(c(3, 2, 0, 0)), Some(c(0, 5, 0, 0))), Proof::Improved(0, 3));
        assert!(matches!(judge(Some(c(3, 2, 0, 0)), Some(c(3, 2, 0, 0))), Proof::No(_)), "not strictly more");
        assert!(matches!(judge(Some(c(4, 0, 2, 0)), Some(c(3, 0, 1, 0))), Proof::No(_)), "a new skip");
        assert!(matches!(judge(Some(c(3, 2, 0, 0)), None), Proof::No(_)));
        assert!(matches!(judge(None, None), Proof::No(_)));
    }

    #[test]
    fn callers_ride_on_proven_callees() {
        let t = |i: &str, l: &[&str]| (i.to_owned(), l.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>());
        let touched = BTreeMap::from([
            ("A.Leaf".to_owned(), t("leaf", &["let x = 1;"])),
            ("A.Caller".to_owned(), t("caller", &["super::leaf(world, p, 0, d);", "leaf(world, p, 1, d);", "}"])),
            ("A.Mixed".to_owned(), t("mixed", &["leaf(world, p, 0, d);", "let y = 2;"])),
            ("A.Prefix".to_owned(), t("prefix", &["unleaf(world);"])),
        ]);
        let status = BTreeMap::from([("A.Leaf".to_owned(), c(2, 0, 0, 0))]);
        let p = prove(&touched, &status, &BTreeMap::new());
        assert_eq!(p["A.Leaf"], Proof::Pass(2));
        assert_eq!(p["A.Caller"], Proof::Caller);
        assert!(matches!(p["A.Mixed"], Proof::No(_)), "a non-call line");
        assert!(matches!(p["A.Prefix"], Proof::No(_)), "unleaf( is not leaf(");
        let failing = BTreeMap::from([("A.Leaf".to_owned(), c(0, 2, 0, 0))]);
        assert!(matches!(prove(&touched, &failing, &BTreeMap::new())["A.Caller"], Proof::No(_)), "an unproven callee carries nothing");
    }
}

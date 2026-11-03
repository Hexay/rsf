//! A window replay's numbers (its multi report.json) against an entry's expectations.

use std::path::Path;

use serde_json::Value;

use super::entry::Expect;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Outcome {
    pub actions: u64,
    pub differ: u64,
    pub unmapped: u64,
    pub kicked: u64,
    pub unequal_probes: u64,
    /// `None`: the report has no `state` section (no end saves).
    pub state_diffs: Option<u64>,
    pub causes: Vec<String>,
}

/// `<kind> @ <target>: <reason>` (digits already masked by `causes.rs`).
pub fn cause_key(c: &Value) -> String {
    let s = |k: &str| c[k].as_str().unwrap_or("-").to_owned();
    format!("{} @ {}: {}", s("kind"), s("target"), s("reason"))
}

pub fn from_report(r: &Value) -> Outcome {
    let t = &r["totals"];
    let n = |v: &Value| v.as_u64().unwrap_or(0);
    let list = |v: &Value| v.as_array().map_or(&[][..], Vec::as_slice).to_vec();
    let mut causes: Vec<String> = list(&r["causes"]).iter().chain(list(&r["console"]["causes"]).iter()).map(cause_key).collect();
    causes.sort();
    causes.dedup();
    Outcome {
        actions: n(&t["actions"]),
        differ: n(&t["differ"]),
        unmapped: n(&t["unmapped"]),
        kicked: n(&t["kicked"]),
        unequal_probes: n(&r["probes"]["totals"]["unequal"]),
        state_diffs: r["state"]["totals"]["differences"].as_u64(),
        causes,
    }
}

pub fn load(report: &Path) -> Result<Outcome, String> {
    let s = std::fs::read_to_string(report).map_err(|e| format!("{}: {e}", report.display()))?;
    let v: Value = serde_json::from_str(&s).map_err(|e| format!("{}: {e}", report.display()))?;
    Ok(from_report(&v))
}

/// The current numbers as expectations (a fresh pin).
pub fn baseline(o: &Outcome) -> Expect {
    Expect {
        max_differ: o.differ,
        max_unmapped: o.unmapped,
        max_kicked: o.kicked,
        max_unequal_probes: o.unequal_probes,
        max_state_diffs: o.state_diffs,
        absent: Vec::new(),
        causes: o.causes.clone(),
    }
}

fn metrics(e: &Expect, o: &Outcome) -> [(&'static str, u64, u64); 4] {
    [
        ("differ", o.differ, e.max_differ),
        ("unmapped", o.unmapped, e.max_unmapped),
        ("kicked", o.kicked, e.max_kicked),
        ("probes≠", o.unequal_probes, e.max_unequal_probes),
    ]
}

/// What got worse (empty = pass) and what got better (tighten with `--update`).
pub fn judge(e: &Expect, o: &Outcome) -> (Vec<String>, Vec<String>) {
    let (mut worse, mut better) = (Vec::new(), Vec::new());
    for (k, now, max) in metrics(e, o) {
        if now > max {
            worse.push(format!("{k} {now}>{max}"));
        } else if now < max {
            better.push(format!("{k} {now}<{max}"));
        }
    }
    match (e.max_state_diffs, o.state_diffs) {
        (Some(max), Some(now)) if now > max => worse.push(format!("state≠ {now}>{max}")),
        (Some(max), Some(now)) if now < max => better.push(format!("state≠ {now}<{max}")),
        (Some(_), None) => worse.push("state≠ not measured (end saves gone?)".into()),
        (None, Some(now)) => better.push(format!("state≠ {now} unchecked")),
        _ => {}
    }
    for a in &e.absent {
        if let Some(c) = o.causes.iter().find(|c| c.contains(a.as_str())) {
            worse.push(format!("cause back: {c}"));
        }
    }
    let gone = e.causes.iter().filter(|c| !o.causes.contains(c)).count();
    if gone > 0 {
        better.push(format!("{gone} cause(s) gone"));
    }
    (worse, better)
}

/// Ceilings lowered to the current numbers; causes gone since the last update join `absent`.
pub fn tighten(e: &Expect, o: &Outcome) -> Expect {
    let mut absent = e.absent.clone();
    for c in e.causes.iter().filter(|c| !o.causes.contains(c)) {
        if !absent.contains(c) {
            absent.push(c.clone());
        }
    }
    Expect {
        max_differ: e.max_differ.min(o.differ),
        max_unmapped: e.max_unmapped.min(o.unmapped),
        max_kicked: e.max_kicked.min(o.kicked),
        max_unequal_probes: e.max_unequal_probes.min(o.unequal_probes),
        max_state_diffs: match (e.max_state_diffs, o.state_diffs) {
            (Some(max), Some(now)) => Some(max.min(now)),
            (max, now) => max.or(now),
        },
        absent,
        causes: o.causes.clone(),
    }
}

pub fn summary(o: &Outcome) -> String {
    let state = o.state_diffs.map_or(String::new(), |n| format!(", {n} state≠"));
    format!(
        "{}/{} differ, {} unmapped, {} kicked, {} probes≠{state}, {} causes",
        o.differ, o.actions, o.unmapped, o.kicked, o.unequal_probes, o.causes.len()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn out(differ: u64, causes: &[&str]) -> Outcome {
        Outcome { actions: 10, differ, causes: causes.iter().map(|s| (*s).to_owned()).collect(), ..Outcome::default() }
    }

    #[test]
    fn ratchet_only_tightens_and_remembers_fixed_causes() {
        let e = baseline(&out(3, &["a @ -: x", "b @ -: y"]));
        let better = out(2, &["b @ -: y"]);
        assert!(judge(&e, &better).0.is_empty());
        let t = tighten(&e, &better);
        assert_eq!((t.max_differ, t.absent.clone()), (2, vec!["a @ -: x".to_owned()]));
        assert_eq!(tighten(&t, &out(5, &[])).max_differ, 2);
        let (worse, _) = judge(&t, &out(3, &["a @ -: x"]));
        assert_eq!(worse, ["differ 3>2", "cause back: a @ -: x"]);
    }

    #[test]
    fn state_ceiling_is_unchecked_until_measured_then_ratchets() {
        let old = baseline(&out(3, &[]));
        assert_eq!(old.max_state_diffs, None);
        let measured = Outcome { state_diffs: Some(9), ..out(3, &[]) };
        assert!(judge(&old, &measured).0.is_empty(), "an old pin keeps passing");
        let t = tighten(&old, &measured);
        assert_eq!(t.max_state_diffs, Some(9));
        assert_eq!(tighten(&t, &Outcome { state_diffs: Some(12), ..out(3, &[]) }).max_state_diffs, Some(9));
        assert_eq!(judge(&t, &Outcome { state_diffs: Some(10), ..out(3, &[]) }).0, ["state≠ 10>9"]);
        assert_eq!(judge(&t, &out(3, &[])).0.len(), 1, "a pinned ceiling needs the measurement");
        let r = serde_json::json!({"totals": {}, "state": {"totals": {"differences": 4}}});
        assert_eq!(from_report(&r).state_diffs, Some(4));
    }

    #[test]
    fn report_numbers_and_cause_keys() {
        let r = serde_json::json!({
            "totals": {"actions": 7, "differ": 2, "unmapped": 1, "kicked": 0},
            "probes": {"totals": {"unequal": 4}},
            "causes": [{"kind": "rpc fire missing rpc x", "target": "mortar.entity", "reason": "-", "count": 2}],
        });
        let o = from_report(&r);
        assert_eq!((o.actions, o.differ, o.unmapped, o.unequal_probes), (7, 2, 1, 4));
        assert_eq!(o.causes, ["rpc fire missing rpc x @ mortar.entity: -"]);
    }
}

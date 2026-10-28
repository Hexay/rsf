//! A run's findings from its scenario records: divergence causes merged across scenarios and
//! ranked by frequency × novelty, and the regression candidates.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Serialize;

use crate::replay::Example;
use crate::scenario::Record;

#[derive(Debug, Serialize)]
pub struct RankedCause {
    pub kind: String,
    pub target: String,
    pub reason: String,
    pub count: u64,
    pub scenarios: Vec<u32>,
    /// Earlier runs that hit this cause.
    pub seen_before: usize,
    /// `1 / (1 + seen_before)`.
    pub novelty: f64,
    pub score: f64,
    pub example: Option<(u32, Example)>,
}

#[derive(Debug, Serialize)]
pub struct Candidate {
    pub scenario: u32,
    pub conn: u64,
    pub userid: u64,
    pub actions: usize,
    pub new_keys: usize,
}

fn cause_id(kind: &str, target: &str, reason: &str) -> String {
    format!("{kind} | {target} | {reason}")
}

/// Cause id → runs that hit it (`out/botfarm/causes.json`).
pub type History = BTreeMap<String, Vec<String>>;

pub fn load_history(p: &Path) -> History {
    std::fs::read_to_string(p)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

/// Ranks this run's causes against the history of other runs, and records this run in it.
pub fn rank(records: &[Record], history: &mut History, run: &str) -> Vec<RankedCause> {
    let mut by: BTreeMap<String, RankedCause> = BTreeMap::new();
    for r in records {
        for c in r.replay.iter().flat_map(|x| &x.causes) {
            let id = cause_id(&c.kind, &c.target, &c.reason);
            let e = by.entry(id).or_insert_with(|| RankedCause {
                kind: c.kind.clone(),
                target: c.target.clone(),
                reason: c.reason.clone(),
                count: 0,
                scenarios: Vec::new(),
                seen_before: 0,
                novelty: 1.0,
                score: 0.0,
                example: None,
            });
            e.count += c.count;
            if !e.scenarios.contains(&r.n) {
                e.scenarios.push(r.n);
            }
            if e.example.is_none() {
                e.example = c.example.clone().map(|x| (r.n, x));
            }
        }
    }
    let mut out: Vec<RankedCause> = by
        .into_iter()
        .map(|(id, mut c)| {
            let runs = history.entry(id).or_default();
            c.seen_before = runs.iter().filter(|r| r.as_str() != run).count();
            if !runs.iter().any(|r| r == run) {
                runs.push(run.to_owned());
            }
            c.novelty = 1.0 / (1.0 + c.seen_before as f64);
            c.score = c.count as f64 * c.novelty;
            c
        })
        .collect();
    out.sort_by(|a, b| {
        b.score
            .total_cmp(&a.score)
            .then_with(|| b.count.cmp(&a.count))
    });
    out
}

/// Fully equal sessions of scenarios that added coverage (their captures are kept).
pub fn candidates(records: &[Record]) -> Vec<Candidate> {
    records
        .iter()
        .filter(|r| r.status == "ok" && !r.new_keys.is_empty())
        .flat_map(|r| {
            r.replay
                .iter()
                .flat_map(|x| &x.connections)
                .filter(|c| {
                    c.actions > 0
                        && c.differ == 0
                        && c.kicked.is_none()
                        && c.first_divergence.is_none()
                })
                .map(|c| Candidate {
                    scenario: r.n,
                    conn: c.conn,
                    userid: c.userid,
                    actions: c.actions,
                    new_keys: r.new_keys.len(),
                })
        })
        .collect()
}

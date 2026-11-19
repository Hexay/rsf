//! Ours against ours: where two runs' draw logs part (a change against its baseline, or a
//! normal run against a canary run).

use std::collections::BTreeMap;

use serde_json::{Value, json};

use super::{Log, Rec};

/// How far ahead a record that one run has and the other lacks is looked for.
const LOOKAHEAD: usize = 16;

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    /// `n` records only in A before the runs line up again.
    OnlyA(usize),
    OnlyB(usize),
    /// Same site and caller, other generator, state or draw count.
    Changed,
    /// Other sites, no realignment within [`LOOKAHEAD`].
    Different,
}

#[derive(Debug, Clone)]
pub struct Parting {
    /// Index in A's sequence (B's is `index` too, before the realignment).
    pub index: usize,
    pub kind: Kind,
    pub a: Option<Rec>,
    pub b: Option<Rec>,
}

pub struct Ab<'a> {
    pub a: &'a Log,
    pub b: &'a Log,
    pub first: Option<Parting>,
    /// Over `sim` records only: the first unpinned draw that differs.
    pub sim: Option<Parting>,
    /// Per site, B's `sim` draws from [`Ab::sim`] on whose start state A never had.
    pub shifted: BTreeMap<String, usize>,
}

fn same_place(x: &Rec, y: &Rec) -> bool {
    x.site == y.site && x.source == y.source && x.at_file() == y.at_file()
}

/// The first index where `a` and `b` part under `same`, and how.
fn part(a: &[&Rec], b: &[&Rec], same: impl Fn(&Rec, &Rec) -> bool) -> Option<Parting> {
    let i = (0..a.len().max(b.len())).find(|&i| match (a.get(i), b.get(i)) {
        (Some(x), Some(y)) => !same(x, y),
        _ => true,
    })?;
    // One record realigning is enough: a draw inserted per container interleaves every few records.
    let lines_up = |x: &[&Rec], y: &[&Rec]| x.first().zip(y.first()).is_some_and(|(p, q)| same_place(p, q));
    let kind = if i >= a.len() {
        Kind::OnlyB(b.len() - i)
    } else if i >= b.len() {
        Kind::OnlyA(a.len() - i)
    } else if a[i].site == b[i].site && a[i].at_file() == b[i].at_file() {
        Kind::Changed
    } else if let Some(j) = (1..=LOOKAHEAD).find(|&j| b.len() > i + j && lines_up(&a[i..], &b[i + j..])) {
        Kind::OnlyB(j)
    } else if let Some(j) = (1..=LOOKAHEAD).find(|&j| a.len() > i + j && lines_up(&a[i + j..], &b[i..])) {
        Kind::OnlyA(j)
    } else {
        Kind::Different
    };
    Some(Parting { index: i, kind, a: a.get(i).map(|r| (*r).clone()), b: b.get(i).map(|r| (*r).clone()) })
}

fn exact(x: &Rec, y: &Rec) -> bool {
    same_place(x, y) && x.s0 == y.s0 && x.s1 == y.s1 && x.n == y.n
}

pub fn diff<'a>(a: &'a Log, b: &'a Log) -> Ab<'a> {
    let all = |l: &'a Log| l.recs.iter().collect::<Vec<_>>();
    let sims = |l: &'a Log| l.recs.iter().filter(|r| r.source() == "sim").collect::<Vec<_>>();
    let first = part(&all(a), &all(b), exact);
    let (sa, sb) = (sims(a), sims(b));
    let sim = part(&sa, &sb, |x, y| same_place(x, y) && x.n == y.n);
    let mut shifted: BTreeMap<String, usize> = BTreeMap::new();
    if let Some(p) = &sim {
        let states: std::collections::HashSet<[u32; 4]> = sa.iter().map(|r| r.s0).collect();
        sb.iter().skip(p.index).filter(|r| !states.contains(&r.s0)).for_each(|r| *shifted.entry(r.site.clone()).or_default() += 1);
    }
    Ab { a, b, first, sim, shifted }
}

fn census(l: &Log) -> String {
    let mut by: std::collections::BTreeMap<&str, usize> = std::collections::BTreeMap::new();
    l.recs.iter().for_each(|r| *by.entry(r.source()).or_default() += 1);
    let parts: Vec<String> = by.iter().map(|(g, n)| format!("{n} {g}")).collect();
    format!("{} ({} records: {})", l.path.display(), l.recs.len(), parts.join(", "))
}

pub fn rec_line(r: &Rec, boot: f64) -> String {
    let mut s = format!(
        "#{} t=+{:.3}s frame {} {} [{} n={}{}] at {}",
        r.i.unwrap_or(0),
        r.t - boot,
        r.frame.unwrap_or(0),
        r.site,
        r.source(),
        r.n.unwrap_or(0),
        r.call.map_or(String::new(), |c| format!(" call {c}")),
        r.place()
    );
    if let Some(st) = r.stack.as_ref().filter(|s| !s.is_empty()) {
        s.push_str(&format!("\n        stack: {}", st.join(" < ")));
    }
    s
}

fn parting_text(p: &Parting, what: &str, ab: &Ab) -> String {
    let side = |r: &Option<Rec>, l: &Log| r.as_ref().map_or("(ends)".to_owned(), |r| rec_line(r, l.boot));
    let how = match p.kind {
        Kind::OnlyA(n) => format!("A has {n} record(s) B lacks"),
        Kind::OnlyB(n) => format!("B has {n} extra record(s)"),
        Kind::Changed => "same site and caller, other generator, state or count".to_owned(),
        Kind::Different => "different draws".to_owned(),
    };
    format!("{what} at its #{}: {how}\n  A: {}\n  B: {}\n", p.index, side(&p.a, ab.a), side(&p.b, ab.b))
}

fn parting_json(p: &Option<Parting>) -> Value {
    p.as_ref().map_or(Value::Null, |p| {
        json!({
            "index": p.index,
            "kind": format!("{:?}", p.kind),
            "a": p.a.as_ref().map(|r| json!({"site": r.site, "gen": r.source(), "t": r.t, "i": r.i, "at": r.at, "sys": r.sys})),
            "b": p.b.as_ref().map(|r| json!({"site": r.site, "gen": r.source(), "t": r.t, "i": r.i, "at": r.at, "sys": r.sys})),
        })
    })
}

impl Ab<'_> {
    pub fn render(&self) -> (String, Value, bool) {
        let mut t = format!("randdiff A: {}\n         B: {}\n", census(self.a), census(self.b));
        match &self.first {
            None => t.push_str("identical draw sequences\n"),
            Some(p) => t.push_str(&parting_text(p, "first parting: record", self)),
        }
        if let Some(p) = &self.sim {
            t.push_str(&parting_text(p, "unpinned draws part: draw", self));
            let total: usize = self.shifted.values().sum();
            t.push_str(&format!("  → {total} unpinned draws in B from there on start from a state A never had, by site:\n"));
            for (site, n) in &self.shifted {
                t.push_str(&format!("      {n:>6} {site}\n"));
            }
        }
        let json = json!({ "first": parting_json(&self.first), "sim": parting_json(&self.sim), "shifted": self.shifted });
        (t, json, self.first.is_none())
    }
}

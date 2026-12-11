//! Vanilla's recorded calls against ours' draw log: per site, call k of the pins (what ours'
//! replay had) against ours' draws in that call.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::Path;

use serde_json::{Value, json};

use super::ab::rec_line;
use super::{Log, Rec};
use crate::draws;

/// Seconds a pinned call may sit off vanilla's time (after the median offset) before it counts
/// as drawn by another event.
pub const TOL: f64 = 0.25;

type State = [u32; 4];

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    /// Vanilla made the call; ours never opened it.
    Missing,
    /// Ours opened it, but the stream never reached vanilla's end state (ours drew less).
    Incomplete,
    /// Ours drew it this many seconds away from vanilla (another event consumed it).
    Moved(f64),
    /// Ours drew the site from SimRng after the recorded calls ran out (ours drew more calls).
    Extra,
}

#[derive(Debug, Clone)]
pub struct Mismatch {
    pub site: String,
    pub call: usize,
    pub kind: Kind,
    /// On ours' timeline (vanilla's time + offset when ours has nothing).
    pub t: f64,
    pub vanilla_n: Option<u64>,
    pub ours: Option<Rec>,
}

pub struct SiteRow {
    pub site: String,
    pub vanilla: usize,
    pub pinned: usize,
    pub sim: usize,
    /// Calls of owners ours never drew for (`diff`'s owners: Gen2 animals no ours `tag` names): not searched.
    pub unrun: usize,
    pub first: Option<Mismatch>,
}

pub struct Report<'a> {
    pub ours: &'a Log,
    pub vanilla: &'a Log,
    pub offset: Option<f64>,
    pub rows: Vec<SiteRow>,
    /// Sites vanilla never recorded that ours draws from SimRng: (site, records, draws, first).
    pub sim_only: Vec<(String, usize, u64, Rec)>,
}

fn steps(s0: State, s1: State) -> u64 {
    let mut g = rsf_server::rand::UnityRandom::from_state(s0);
    for n in 0..4096 {
        if g.s == s1 {
            return n;
        }
        g.next_u32();
    }
    0
}

/// The pins' calls per site; vanilla's whole recording when there is no pins file.
fn pinned_calls(pins: &Path, outer: &[&draws::Rec]) -> Result<BTreeMap<String, Vec<(State, State)>>, String> {
    if !pins.exists() {
        let mut m: BTreeMap<String, Vec<(State, State)>> = BTreeMap::new();
        outer.iter().for_each(|r| m.entry(r.site.clone()).or_default().push((r.s0, r.s1)));
        return Ok(m);
    }
    let text = std::fs::read_to_string(pins).map_err(|e| format!("{}: {e}", pins.display()))?;
    let v: Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", pins.display()))?;
    let d: BTreeMap<String, Vec<[u32; 8]>> = serde_json::from_value(v["draws"].clone()).unwrap_or_default();
    Ok(d.into_iter()
        .map(|(s, calls)| (rsf_server::rand::short_site(&s).to_owned(), calls.into_iter().map(|c| ([c[0], c[1], c[2], c[3]], [c[4], c[5], c[6], c[7]])).collect()))
        .collect())
}

fn median(mut v: Vec<f64>) -> Option<f64> {
    v.sort_by(f64::total_cmp);
    v.get(v.len() / 2).copied()
}

pub fn diff<'a>(vanilla: &'a Log, ours: &'a Log, pins: &Path, tol: f64) -> Result<Report<'a>, String> {
    let capture = vanilla.path.display().to_string();
    let warp = crate::warp::Warp::new(&crate::clock_ticks::load(&capture)?);
    let mut vrecs = draws::load(&capture)?;
    vrecs.iter_mut().for_each(|r| r.t = warp.at(r.t));
    let outer = draws::outermost(&vrecs);
    let calls = pinned_calls(pins, &outer)?;
    let mut when: HashMap<(&str, State, State), VecDeque<f64>> = HashMap::new();
    outer.iter().for_each(|r| when.entry((r.site.as_str(), r.s0, r.s1)).or_default().push_back(r.t));
    let owner: HashMap<(&str, State, State), u64> = outer.iter().filter_map(|r| Some(((r.site.as_str(), r.s0, r.s1), r.ent?))).collect();
    let live: HashSet<u64> = ours.recs.iter().filter_map(|r| r.tag).collect();
    // Owners are the entities vanilla draws for at a site ours draws scoped (Gen2 animals); one ours
    // never drew for is skipped at every site. An entity of a site ours never scopes
    // (NPCVendingMachine.Refill) stays Missing; a log without tags (older binaries) filters nothing.
    let scoped: HashSet<&str> = ours.recs.iter().filter(|r| r.tag.is_some()).map(|r| r.site.as_str()).collect();
    let owners: HashSet<u64> = owner.iter().filter(|((s, _, _), _)| scoped.contains(s)).map(|(_, &e)| e).collect();
    let unrun = |site: &str, s0: &State, s1: &State| owner.get(&(site, *s0, *s1)).is_some_and(|e| owners.contains(e) && !live.contains(e));
    let mut by_call: HashMap<(&str, usize), Vec<&Rec>> = HashMap::new();
    let mut sims: HashMap<&str, Vec<&Rec>> = HashMap::new();
    let mut opened: HashMap<(&str, State), &Rec> = HashMap::new();
    let mut reached: HashSet<State> = HashSet::new();
    for r in &ours.recs {
        match (r.source(), r.call) {
            ("pin", Some(c)) => {
                by_call.entry((r.site.as_str(), c)).or_default().push(r);
                opened.entry((r.site.as_str(), r.s0)).or_insert(r);
                reached.insert(r.s1);
            }
            // vanilla's stream past the last pinned draw (entry_pins::Forced::draw, range_after_recorded)
            ("cursor", _) => {
                opened.entry((r.site.as_str(), r.s0)).or_insert(r);
                reached.insert(r.s1);
            }
            ("sim", _) => sims.entry(r.site.as_str()).or_default().push(r),
            _ => {}
        }
    }
    // Ours' first record of call k: the earliest state on its path ours drew from (entry pins take
    // a site's calls in state-entry order, not k's; the cursor may open a call mid-way).
    let ours_call = |site: &str, k: usize| -> Option<&Rec> {
        let (s0, s1) = calls.get(site)?.get(k)?;
        let mut g = rsf_server::rand::UnityRandom::from_state(*s0);
        (0..steps(*s0, *s1)).find_map(|_| {
            let hit = opened.get(&(site, g.s)).copied();
            g.next_u32();
            hit
        })
    };
    let vt = |site: &str, k: usize| -> Option<f64> {
        let (s0, s1) = calls.get(site)?.get(k)?;
        when.get(&(site, *s0, *s1)).and_then(|q| q.front().copied())
    };
    // Median of per-site medians: one site with many shifted calls (startup loot) must not set it.
    let mut per_site: BTreeMap<&str, Vec<f64>> = BTreeMap::new();
    for (site, list) in &calls {
        let d = (0..list.len()).filter_map(|k| Some(ours_call(site, k)?.t - vt(site, k)?));
        d.for_each(|d| per_site.entry(site.as_str()).or_default().push(d));
    }
    let offset = median(per_site.into_values().filter_map(median).collect());
    let off = offset.unwrap_or(0.0);
    let mut rows = Vec::new();
    for (site, list) in &calls {
        let sim = sims.get(site.as_str()).map_or(&[][..], Vec::as_slice);
        let mut first = None;
        let skipped = list.iter().filter(|(s0, s1)| unrun(site, s0, s1)).count();
        for (k, (s0, s1)) in list.iter().enumerate().filter(|(_, (s0, s1))| !unrun(site, s0, s1)) {
            let at_v = vt(site, k).map(|t| t + off);
            let mk = |kind, t: f64, ours: Option<&Rec>| Mismatch {
                site: site.clone(),
                call: k,
                kind,
                t,
                vanilla_n: Some(steps(*s0, *s1)),
                ours: ours.cloned(),
            };
            let m = match ours_call(site, k) {
                None => Some(mk(Kind::Missing, at_v.unwrap_or(f64::MAX), None)),
                Some(r) if !reached.contains(s1) => Some(mk(Kind::Incomplete, r.t, Some(r))),
                Some(r) => at_v.filter(|v| (r.t - v).abs() > tol).map(|v| mk(Kind::Moved(r.t - v), r.t.min(v), Some(r))),
            };
            if m.is_some() {
                first = m;
                break;
            }
        }
        if first.is_none() {
            first = sim.first().map(|r| Mismatch { site: site.clone(), call: list.len(), kind: Kind::Extra, t: r.t, vanilla_n: None, ours: Some((*r).clone()) });
        }
        let pinned = by_call.keys().filter(|(s, _)| s == site).count();
        rows.push(SiteRow { site: site.clone(), vanilla: list.len(), pinned, sim: sim.len(), unrun: skipped, first });
    }
    let mut sim_only: Vec<(String, usize, u64, Rec)> = sims
        .iter()
        .filter(|(s, _)| !calls.contains_key(**s))
        .map(|(s, rs)| ((*s).to_owned(), rs.len(), rs.iter().filter_map(|r| r.n).sum(), rs[0].clone()))
        .collect();
    sim_only.sort_by(|a, b| a.3.t.total_cmp(&b.3.t));
    Ok(Report { ours, vanilla, offset, rows, sim_only })
}

pub fn kind_text(m: &Mismatch) -> String {
    match m.kind {
        Kind::Missing => format!("vanilla drew it ({} draws), ours never did", m.vanilla_n.unwrap_or(0)),
        Kind::Incomplete => format!("ours drew less than vanilla's {} draws (its end state never reached)", m.vanilla_n.unwrap_or(0)),
        Kind::Moved(d) => format!("ours drew it {d:+.3}s off vanilla's time (another event took the call)"),
        Kind::Extra => "ours drew more calls than vanilla recorded (rest from SimRng)".to_owned(),
    }
}

impl Report<'_> {
    pub fn first(&self) -> Option<&Mismatch> {
        self.rows.iter().filter_map(|r| r.first.as_ref()).min_by(|a, b| a.t.total_cmp(&b.t))
    }

    pub fn render(&self) -> (String, Value, bool) {
        let boot = self.ours.boot;
        let mut t = format!("randdiff vanilla: {} ({} sites)\n         ours: {} ({} records)\n", self.vanilla.path.display(), self.rows.len(), self.ours.path.display(), self.ours.recs.len());
        match self.offset {
            Some(o) => t.push_str(&format!("time offset ours−vanilla {o:+.3}s (median of per-site medians)\n")),
            None => t.push_str("no pinned call matched: times uncalibrated\n"),
        }
        let first = self.first();
        match first {
            None => t.push_str("no recorded site parts\n"),
            Some(m) => {
                t.push_str(&format!("first parting: t=+{:.3}s {} call {}: {}\n", m.t - boot, m.site, m.call, kind_text(m)));
                if let Some(r) = &m.ours {
                    t.push_str(&format!("  ours: {}\n", rec_line(r, boot)));
                }
            }
        }
        t.push_str("per recorded site (vanilla calls / ours pinned calls / ours SimRng draws, first mismatch):\n");
        for r in &self.rows {
            let m = r.first.as_ref().map_or("—".to_owned(), |m| format!("call {} t=+{:.3}s: {}", m.call, m.t - boot, kind_text(m)));
            let unrun = if r.unrun > 0 { format!(" ({} calls of animals ours never ran skipped)", r.unrun) } else { String::new() };
            t.push_str(&format!("  {:<44} {:>4} {:>4} {:>4}  {m}{unrun}\n", r.site, r.vanilla, r.pinned, r.sim));
        }
        if !self.sim_only.is_empty() {
            t.push_str("unrecorded sites ours draws unpinned (its own SimRng stream):\n");
            for (s, n, d, r) in &self.sim_only {
                t.push_str(&format!("  {s:<44} {n:>5} calls {d:>6} draws, first t=+{:.3}s at {}\n", r.t - boot, r.place()));
            }
        }
        let json = json!({
            "offset": self.offset,
            "first": first.map(|m| json!({"site": m.site, "call": m.call, "kind": format!("{:?}", m.kind), "t": m.t - boot, "at": m.ours.as_ref().and_then(|r| r.at.clone())})),
            "mismatched_sites": self.rows.iter().filter(|r| r.first.is_some()).count(),
            "sim_only": self.sim_only.iter().map(|(s, n, d, _)| json!({"site": s, "calls": n, "draws": d})).collect::<Vec<_>>(),
        });
        (t, json, first.is_none())
    }
}

//! Probes in a replay: `--probes <toml>` (default data/probes.toml when vanilla's `probe.jsonl`
//! sits beside the capture; `none` = off) runs ours with `+rsf.probes`, then the two streams are
//! paired per action (`probes.rs`) and each diverging action's first differing call reported.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::align::{LifeReport, WINDOW};
use crate::probes::{self, Diff, Slot, Unequal};
use crate::remap::Remap;
use crate::warp::Warp;

const DEFAULT: &str = "data/probes.toml";

/// Vanilla's probe.jsonl and the config, when both exist.
pub struct Setup {
    pub vanilla: PathBuf,
    pub config: PathBuf,
    warp: Warp,
    /// `vanilla_recs`, read once: the pins and the report both need them.
    recs: std::sync::OnceLock<Result<Vec<probes::Rec>, String>>,
}

pub fn setup(capture: &str, flag: Option<&str>, warp: &Warp) -> Option<Setup> {
    let vanilla = Path::new(capture).with_file_name("probe.jsonl");
    let config = PathBuf::from(flag.unwrap_or(DEFAULT));
    (flag != Some("none") && vanilla.exists() && config.exists()).then(|| Setup { vanilla, config, warp: warp.clone(), recs: Default::default() })
}

impl Setup {
    /// `+rsf.probes`; a `calldiff gen` file (`frame = true`) also arms ours' trace of it (`replay calldiff`).
    pub fn server_args(&self) -> Vec<String> {
        let cfg = self.config.display().to_string();
        let calldiff = std::fs::read_to_string(&self.config).is_ok_and(|s| s.lines().any(|l| l.trim() == "frame = true"));
        let mut v = vec!["+rsf.probes".into(), cfg.clone()];
        if calldiff {
            v.extend(["+rsf.trace".into(), cfg]);
        }
        v
    }

    /// Vanilla's records on the capture's warped clock (`warp.rs`).
    pub fn vanilla_recs(&self) -> Result<&[probes::Rec], String> {
        let recs = self.recs.get_or_init(|| {
            let mut recs = probes::load(&self.vanilla)?;
            for r in &mut recs {
                r.cap_end = self.warp.at(r.cap_end);
                r.t = self.warp.at(r.t);
            }
            Ok(recs)
        });
        recs.as_deref().map_err(Clone::clone)
    }
}

pub struct Member<'a> {
    pub conn: u64,
    pub user: u64,
    pub report: &'a LifeReport,
    pub remap: &'a Remap,
}

/// Each action's windows, as `align::life_report` cuts them.
fn slots(members: &[Member]) -> Vec<Slot> {
    let mut out = Vec::new();
    for (m, mem) in members.iter().enumerate() {
        let (r, (vo, oo)) = (mem.report, mem.report.origins);
        for (k, a) in r.actions.iter().enumerate() {
            let next = r.actions.get(k + 1);
            let vend = next.map_or(f64::INFINITY, |b| b.vanilla_t).min(a.vanilla_t + WINDOW);
            let oend = next.map_or(f64::INFINITY, |b| b.ours_t).min(a.ours_t + WINDOW);
            out.push(Slot { member: m, n: k, user: mem.user, van: (vo + a.vanilla_t, vo + vend), ours: (oo + a.ours_t, oo + oend) });
        }
    }
    out
}

/// Ours' records up to vanilla's last one (on ours' clock by the first member's origins): the
/// replay lingers `client::LINGER` s past the last packet, beyond vanilla's capture.
fn within_capture(van: &[probes::Rec], our: Vec<probes::Rec>, members: &[Member]) -> Vec<probes::Rec> {
    let (Some(end), Some(m)) = (van.iter().map(|r| r.t).reduce(f64::max), members.first()) else { return our };
    let (vo, oo) = m.report.origins;
    our.into_iter().filter(|r| r.t <= end - vo + oo).collect()
}

/// Ours for vanilla's net id `v` in member `m`'s slot. Net ids are server-wide, so an id only
/// another member's messages named (a gun this one never touched, ticking in its window) takes
/// that member's match: its own first, then any member's sure match, then a look-alike.
fn ours_id(members: &[Member], m: usize, v: u64) -> Option<u64> {
    members[m]
        .remap
        .last(v)
        .or_else(|| members.iter().find_map(|x| x.remap.map.get(&v).copied()))
        .or_else(|| members.iter().find_map(|x| x.remap.last(v)))
}

/// What a comparison yields: report.json's `probes`, and each action's first differing call
/// by `(conn, action n)` for the triage.
pub struct Compared {
    pub json: Value,
    pub first: HashMap<(u64, usize), Unequal>,
}

/// Vanilla's records against ours (`ours`: the replay's `probe.jsonl`, `probe.fns.json` beside
/// it): the totals line and the first differing call of each diverging action, appended to `text`.
/// `unseen`: vanilla net ids ours cannot have (`multi_pins::unseen`). `pins`: the run's pins file.
pub fn compare(s: &Setup, ours: &Path, pins: &Path, members: &[Member], unseen: &HashSet<u64>, text: &mut String) -> Result<Compared, String> {
    let van = s.vanilla_recs()?;
    let our = if ours.exists() { within_capture(van, probes::load(ours)?, members) } else { Vec::new() };
    let probed = probes::instrumented(ours, &our);
    let slots = slots(members);
    let frame = crate::probe_resplit::longest_frame(pins);
    let scope = probes::Scope { instrumented: probed.as_ref(), unseen: Some(unseen), frame };
    let d = probes::diff(van, &our, &slots, &|m, v| ours_id(members, m, v), &scope);
    if let Some(line) = armed_line(ours, probed.as_ref()) {
        eprintln!("{line}");
        _ = write!(text, "\n{line}");
    }
    text.push_str(&self::text(&d, &slots, members));
    let json = serde_json::json!({ "vanilla": s.vanilla, "ours": ours, "totals": d.totals, "first": d.first });
    let first = d
        .first
        .into_iter()
        .map(|(i, u)| {
            let m = &members[slots[i].member];
            ((m.conn, m.report.actions[slots[i].n].n), u)
        })
        .collect();
    Ok(Compared { json, first })
}

pub fn text(d: &Diff, slots: &[Slot], members: &[Member]) -> String {
    let t = &d.totals;
    let mut s = format!(
        "\n== probes: {} paired, {} unequal, unpaired {} vanilla / {} ours, outside action windows {} vanilla / {} ours, \
         {} vanilla at fns ours has no probe at, {} in capped seconds, {} vanilla on unseen entities (unpaired)\n",
        t.paired, t.unequal, t.unpaired_vanilla, t.unpaired_ours, t.outside_vanilla, t.outside_ours, t.unprobed_vanilla, t.capped,
        t.unseen_vanilla
    );
    for (f, [unequal, van, ours]) in &t.by_fn {
        _ = writeln!(s, "  site {f}: {unequal} unequal, unpaired {van} vanilla / {ours} ours");
    }
    for (&i, u) in &d.first {
        let (slot, m) = (&slots[i], &members[slots[i].member]);
        let a = &m.report.actions[slot.n];
        _ = writeln!(s, "  conn {} #{} {} at {:.3}s: {} ent {} user {}", m.conn, a.n, a.label, a.vanilla_t, u.f, opt(u.ent), opt(u.user));
        _ = writeln!(s, "      {}", detail(u));
    }
    s
}

/// `== probes: N of M config fns armed; unarmed: …` from probe.fns.json's `config` (ours'
/// configured fns) against what ours can record; `None` for a server too old to list `config`.
fn armed_line(ours: &Path, probed: Option<&HashSet<String>>) -> Option<String> {
    #[derive(serde::Deserialize)]
    struct F {
        #[serde(default)]
        config: Vec<String>,
        #[serde(default)]
        hit_only: Vec<String>,
    }
    let f: F = serde_json::from_str(&std::fs::read_to_string(ours.with_file_name("probe.fns.json")).ok()?).ok()?;
    if f.config.is_empty() {
        return None;
    }
    let unarmed: Vec<&String> = f.config.iter().filter(|c| !probed.is_some_and(|p| p.contains(*c))).collect();
    let mut s = format!("== probes: {} of {} config fns armed", f.config.len() - unarmed.len(), f.config.len());
    if !unarmed.is_empty() {
        let show = |c: &&String| if f.hit_only.contains(c) { format!("{c} (#[hit] only)") } else { c.to_string() };
        let list: Vec<String> = unarmed.iter().take(20).map(show).collect();
        let more = if unarmed.len() > 20 { format!(", … (+{})", unarmed.len() - 20) } else { String::new() };
        _ = write!(s, "; unarmed (vanilla's records there are dropped): {}{more}", list.join(", "));
    }
    Some(s)
}

/// One line: the first differing field and both values, or which side alone made the call.
pub fn detail(u: &Unequal) -> String {
    match u.kind {
        "unequal" => {
            let more = if u.fields.len() > 1 { format!(" (also {})", u.fields[1..].join(", ")) } else { String::new() };
            format!("{}{more}: vanilla {}  ours {}", u.field, show(&u.vanilla), show(&u.ours))
        }
        "vanilla only" => format!("called by vanilla only: {}", u.vanilla),
        crate::probes::UNSEEN => format!("called by vanilla only, on an entity no client saw: {}", u.vanilla),
        _ => format!("called by ours only: {}", u.ours),
    }
}

fn opt(v: Option<u64>) -> String {
    v.map_or("-".into(), |x| x.to_string())
}

/// A value as floats and bits: `"0x3f800000"` → `1 (0x3f800000)`, vectors element-wise.
pub fn show(v: &Value) -> String {
    match v {
        Value::Array(xs) if xs.iter().all(|x| float(x).is_some()) => {
            let fs: Vec<String> = xs.iter().filter_map(float).collect();
            let bs: Vec<&str> = xs.iter().filter_map(Value::as_str).collect();
            format!("[{}] ({})", fs.join(", "), bs.join(" "))
        }
        _ => match (float(v), v.as_str()) {
            (Some(f), Some(b)) => format!("{f} ({b})"),
            _ => v.to_string(),
        },
    }
}

fn float(v: &Value) -> Option<String> {
    let h = v.as_str()?.strip_prefix("0x")?;
    match h.len() {
        8 => u32::from_str_radix(h, 16).ok().map(|b| f32::from_bits(b).to_string()),
        16 => u64::from_str_radix(h, 16).ok().map(|b| f64::from_bits(b).to_string()),
        _ => None,
    }
}

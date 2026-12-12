//! An upstream cause for each differing action our server logged no `rsf_server::validate` line
//! for (`causes.rs`): the first differing key's message, followed to the other side. See
//! docs/net/replay/SESSIONS.md § Several sessions (`upstream`).

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use capdiff::names::Names;

use crate::align::{Action, Divergence};
use crate::causes::validate_reason;
use crate::events::{Event, Events};
use crate::remap::Remap;
use crate::server::LogLine;

/// `tools/send-sites.sh`'s table: `<name>\t<vanilla Type.Method,…>\t<ours file,…>`.
const SITES: &str = "data/replay-send-sites.tsv";

/// One side of an action's window: `[from, to)` on that session's clock and its target.
#[derive(Clone, Copy)]
pub struct Span {
    pub from: f64,
    pub to: f64,
    pub target: Option<u64>,
}

pub struct Sides<'a> {
    pub ve: &'a Events,
    pub oe: &'a Events,
    pub remap: &'a Remap,
    pub logs: &'a [LogLine],
    pub names: &'a Names,
}

/// RPC names our server has no handler for (its "has no M1 handler" line, logged once per id).
fn unported(logs: &[LogLine], names: &Names) -> HashSet<String> {
    logs.iter()
        .filter_map(|l| l.message.strip_prefix("RPC ")?.split_once(" has no M")?.0.parse().ok())
        .map(|id| names.get(id))
        .collect()
}

/// Sets `upstream` on every differing action without a validate reason; `spans` are
/// `(vanilla, ours)` per action. In order: the action itself unported, the life's first
/// divergence when it has a reason and comes no later, else the first differing key followed.
pub fn attach(actions: &mut [Action], spans: &[(Span, Span)], s: &Sides, first: Option<&Divergence>) {
    let unported = unported(s.logs, s.names);
    let first = first.and_then(|d| Some((d.vanilla_t, validate_reason(&d.log)?)));
    // map last, so its pairs win over look-alike ones
    let inverse: HashMap<u64, u64> =
        s.remap.weak.iter().chain(&s.remap.settled).chain(&s.remap.map).map(|(&v, &o)| (o, v)).collect();
    for (a, &(v, o)) in actions.iter_mut().zip(spans) {
        if !a.differs() || validate_reason(&a.log).is_some() {
            continue;
        }
        a.upstream = Some(match (own(a, &unported), &first) {
            (Some(r), _) => r,
            (None, Some((t, r))) if *t <= a.vanilla_t => format!("after the first divergence: {r}"),
            _ => follow(a, v, o, s, &inverse),
        });
    }
}

/// The action's own RPC or console command has no handler in ours.
fn own(a: &Action, unported: &HashSet<String>) -> Option<String> {
    if let Some(r) = a.label.strip_prefix("rpc ")
        && unported.contains(r)
    {
        return Some(format!("ours has no handler for rpc {r}"));
    }
    // Gotcha: the log is every connection's, so only a console action's own window may own it
    if a.label != "ConsoleCommand" {
        return None;
    }
    let c = a.log.iter().find_map(|l| l.split_once(" console: ")?.1.strip_suffix(" not handled"))?;
    Some(format!("ours has no console command {c}"))
}

/// The first differing key's message on its side, looked for on the other: its entity never
/// networked there, sent off-window, or never sent.
fn follow(a: &Action, v: Span, o: Span, s: &Sides, inverse: &HashMap<u64, u64>) -> String {
    let (missing, key) = match (a.missing.first(), a.extra.first()) {
        (Some(k), _) => (true, k),
        (None, Some(k)) => (false, k),
        (None, None) => return "-".into(),
    };
    let (this, other, w, ow, they) = if missing { (s.ve, s.oe, v, o, "ours") } else { (s.oe, s.ve, o, v, "vanilla") };
    let Some(e) = this.find(w.from, w.to, w.target, key) else { return "-".into() };
    let site = site(&e.kind);
    let id = match e.entity {
        0 => 0,
        x if missing => s.remap.last(x).unwrap_or(x),
        x => inverse.get(&x).copied().unwrap_or(x),
    };
    let what = this.prefab(e.entity).unwrap_or(if e.entity == 0 { "-" } else { "entity" });
    if id != 0 && !other.events.iter().any(|x| x.entity == id) {
        return format!("{they} never networks this {what}{site}");
    }
    let expect = ow.from + (e.t - w.from);
    let near = other
        .events
        .iter()
        .filter(|x| x.kind == e.kind && x.entity == id)
        .min_by(|a, b| (a.t - expect).abs().total_cmp(&(b.t - expect).abs()));
    match near {
        Some(x) => format!("{they} sends it {} on {what}{site}", shift(x, expect)),
        None => format!("{they} never sends {} on {what}{site}", e.kind),
    }
}

/// How far off the other side's nearest same message is, bucketed so causes group.
fn shift(x: &Event, expect: f64) -> &'static str {
    let dt = x.t - expect;
    match (dt < 0.0, dt.abs()) {
        (_, d) if d < 1.5 => "within the window (role or count differs)",
        (true, d) if d < 5.0 => "earlier, 1.5-5 s",
        (true, d) if d < 30.0 => "earlier, 5-30 s",
        (true, _) => "earlier, over 30 s",
        (false, d) if d < 5.0 => "later, 1.5-5 s",
        (false, d) if d < 30.0 => "later, 5-30 s",
        (false, _) => "later, over 30 s",
    }
}

/// ` [vanilla: …; ours: …]` for an RPC or console command the table knows.
fn site(kind: &str) -> String {
    static TABLE: OnceLock<HashMap<String, (String, String)>> = OnceLock::new();
    let table = TABLE.get_or_init(|| {
        std::fs::read_to_string(SITES)
            .unwrap_or_default()
            .lines()
            .filter_map(|l| {
                let mut f = l.split('\t');
                Some((f.next()?.to_owned(), (f.next()?.to_owned(), f.next().unwrap_or("").to_owned())))
            })
            .collect()
    });
    let name = kind.strip_prefix("rpc ").or_else(|| kind.strip_prefix("console ")).unwrap_or("");
    match table.get(name) {
        Some((van, ours)) => format!(" [vanilla: {}; ours: {}]", or_dash(van), or_dash(ours)),
        None => String::new(),
    }
}

/// `-`: no string literal of the name there (ours may still send it through a typed helper).
fn or_dash(s: &str) -> &str {
    if s.is_empty() { "-" } else { s }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use capdiff::names::Names;

    use super::{Event, Sides, Span, follow, shift};
    use crate::events::Events;
    use crate::remap::Remap;

    fn ev(t: f64, kind: &str, entity: u64) -> Event {
        Event { t, kind: kind.into(), entity, dist: 0.0 }
    }

    fn events(v: Vec<Event>) -> Events {
        Events { events: v, held: Default::default(), own: Some(1) }
    }

    /// `rpc addui(other)` vanilla sent on entity 5 at 1.2 s, against ours' `events`.
    fn missing_addui(ours: Vec<Event>) -> String {
        let ve = events(vec![ev(0.0, "spawn drone.deployed", 5), ev(1.2, "rpc addui", 5)]);
        let oe = events(ours);
        let (remap, names) = (Remap::default(), Names::default());
        let s = Sides { ve: &ve, oe: &oe, remap: &remap, logs: &[], names: &names };
        let a = crate::align::Action {
            n: 1,
            label: "ConsoleCommand".into(),
            target: None,
            vanilla_t: 1.0,
            ours_t: 1.0,
            vanilla: Vec::new(),
            ours: Vec::new(),
            vanilla_sent: Vec::new(),
            ours_sent: Vec::new(),
            missing: vec!["rpc addui(other)".into()],
            extra: Vec::new(),
            allowed: Vec::new(),
            unmapped: None,
            payload: None,
            log: Vec::new(),
            upstream: None,
            replies: Default::default(),
        };
        let span = Span { from: 1.0, to: 2.0, target: None };
        follow(&a, span, span, &s, &HashMap::new())
    }

    #[test]
    fn a_missing_message_follows_its_entity_to_ours() {
        assert!(missing_addui(vec![]).starts_with("ours never networks this drone.deployed"));
        assert!(missing_addui(vec![ev(0.0, "update", 5)]).starts_with("ours never sends rpc addui on drone.deployed"));
        assert!(missing_addui(vec![ev(0.0, "update", 5), ev(10.0, "rpc addui", 5)]).starts_with("ours sends it later, 5-30 s"));
    }

    #[test]
    fn shifts_bucket_by_direction_and_size() {
        let at = |t| Event { t, kind: "rpc x".into(), entity: 1, dist: 0.0 };
        assert_eq!(shift(&at(10.5), 10.0), "within the window (role or count differs)");
        assert_eq!(shift(&at(13.0), 10.0), "later, 1.5-5 s");
        assert_eq!(shift(&at(2.0), 10.0), "earlier, 5-30 s");
        assert_eq!(shift(&at(50.0), 10.0), "later, over 30 s");
    }
}

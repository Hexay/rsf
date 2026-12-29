//! `outside≠`: the server's packets no action's window judges (sent after it, or skipped by `Events::key` inside
//! it), vanilla against ours by kind and entity. Reported only: no verdict, total or first divergence reads it.
//! docs/net/replay/REGRESS.md § Outside the windows.

pub mod cli;
pub mod gather;
mod pairing;
pub mod report;

use std::collections::{BTreeMap, HashMap};

use serde::Serialize;

use crate::align::LifeReport;
use crate::paired::Pairs;
use gather::{Class, Ev, Raw};
use pairing::Fate;

/// Differences listed per connection.
const LINES: usize = 20;

/// `[vanilla, ours]`.
type Two = [usize; 2];

fn zero(t: &Two) -> bool {
    *t == [0, 0]
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Counts {
    pub sent: Two,
    /// No counterpart in its stretch or a neighbouring one.
    #[serde(skip_serializing_if = "zero")]
    pub only: Two,
    /// Its counterpart is a left-over of a neighbouring stretch or window.
    #[serde(skip_serializing_if = "zero")]
    pub shifted: Two,
    /// Its entity has no counterpart: nothing to compare it with.
    #[serde(skip_serializing_if = "zero")]
    pub unpaired: Two,
}

impl Counts {
    fn count(&mut self, side: usize, f: Fate) {
        self.sent[side] += 1;
        match f {
            Fate::Paired => {}
            Fate::Only => self.only[side] += 1,
            Fate::Shifted => self.shifted[side] += 1,
            Fate::Unpaired => self.unpaired[side] += 1,
        }
    }

    pub fn add(&mut self, o: &Self) {
        for s in 0..2 {
            self.sent[s] += o.sent[s];
            self.only[s] += o.only[s];
            self.shifted[s] += o.shifted[s];
            self.unpaired[s] += o.unpaired[s];
        }
    }

    fn differs(&self) -> bool {
        !(zero(&self.only) && zero(&self.shifted) && zero(&self.unpaired))
    }
}

/// What a packet is about, for the viewer it was sent to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Row {
    /// An entity that was some connection's command target before.
    Linked,
    /// The viewer's own player.
    Own,
    NoEntity,
    Other,
    /// Spawns farther off than `events::NEAR_SPAWN`.
    FarSpawn,
    /// Before the connection's first action (ours sends a join's snapshots after FinishLoading, vanilla before).
    BeforeFirst,
}

/// The last command on an entity: a link by entity, not a cause.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Last {
    pub label: String,
    /// Vanilla's connection and its action number.
    pub conn: u64,
    pub n: usize,
    pub age: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Line {
    pub only: &'static str,
    /// Seconds after that side's FinishLoading.
    pub t: f64,
    pub kind: String,
    /// Vanilla's id.
    pub entity: u64,
    pub row: Row,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last: Option<Last>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Keyed {
    pub row: Row,
    pub key: String,
    #[serde(flatten)]
    pub counts: Counts,
}

/// One connection's result.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Found {
    pub rows: BTreeMap<Row, Counts>,
    /// `only` packets of vanilla's whose recipients the tap didn't record (counted for every session).
    pub recipient_unknown: usize,
    /// Kinds that differ, per row; those of far spawns and before the first action are written in the run's total alone.
    #[serde(serialize_with = "near_kinds")]
    pub kinds: Vec<Keyed>,
    /// Every late packet on a command's target, by the last command's label.
    pub commands: Vec<Keyed>,
    /// Kinds never compared (`gather::Class::Ambient`): totals only.
    pub ambient: BTreeMap<String, Two>,
    pub lines: Vec<Line>,
    /// `only` packets [`Self::lines`] leaves out.
    pub more: usize,
}

fn near_kinds<S: serde::Serializer>(kinds: &[Keyed], s: S) -> Result<S::Ok, S::Error> {
    s.collect_seq(kinds.iter().filter(|k| !matches!(k.row, Row::FarSpawn | Row::BeforeFirst)))
}

/// A connection as [`judge`] reads it.
pub struct Member<'a> {
    pub conn: u64,
    pub raw: &'a Raw,
    pub commands: Vec<Command<'a>>,
}

pub struct Command<'a> {
    pub n: usize,
    pub label: &'a str,
    /// Vanilla's id; `None`: the sender's own player.
    pub target: Option<u64>,
    /// Seconds after each side's FinishLoading.
    pub t: [f64; 2],
}

impl<'a> Member<'a> {
    pub fn of(conn: u64, r: &'a LifeReport) -> Self {
        let rpc = |a: &&crate::align::Action| a.label.starts_with("rpc ");
        let command = |a: &'a crate::align::Action| Command { n: a.n, label: &a.label, target: a.target, t: [a.vanilla_t, a.ours_t] };
        Self { conn, raw: &r.raw, commands: r.actions.iter().filter(rpc).map(command).collect() }
    }
}

struct Sent<'a> {
    /// Unix seconds.
    at: f64,
    conn: u64,
    n: usize,
    label: &'a str,
}

/// Per side: vanilla's id of an entity → every connection's commands on it, in send order.
struct History<'a>([HashMap<u64, Vec<Sent<'a>>>; 2]);

impl<'a> History<'a> {
    fn of(members: &'a [Member]) -> Self {
        let mut h = [HashMap::new(), HashMap::new()];
        for m in members {
            for c in &m.commands {
                // an RPC sent on entity 0 is on nothing: it must not claim every packet without an entity
                let Some(id) = c.target.or(m.raw.sides[0].own).filter(|&id| id != 0) else { continue };
                for (s, map) in h.iter_mut().enumerate() {
                    let sent = Sent { at: m.raw.sides[s].origin + c.t[s], conn: m.conn, n: c.n, label: c.label };
                    map.entry(id).or_insert_with(Vec::new).push(sent);
                }
            }
        }
        h.iter_mut().flat_map(|m| m.values_mut()).for_each(|v| v.sort_by(|a, b| a.at.total_cmp(&b.at)));
        Self(h)
    }

    /// The last command on `id` at or before `at` (unix seconds).
    fn last(&self, side: usize, id: u64, at: f64) -> Option<&Sent<'a>> {
        let v = self.0[side].get(&id)?;
        v[..v.partition_point(|c| c.at <= at)].last()
    }
}

pub fn judge(members: &[Member], pairs: &Pairs) -> Vec<Found> {
    judge_listing(members, pairs, LINES)
}

/// [`judge`] with up to `lines` differences listed per connection.
pub fn judge_listing(members: &[Member], pairs: &Pairs, lines: usize) -> Vec<Found> {
    let history = History::of(members);
    members.iter().map(|m| one(m, pairs, &history, lines)).collect()
}

fn row(e: &Ev, id: u64, own: Option<u64>, linked: bool) -> Row {
    match () {
        () if e.stretch == 0 => Row::BeforeFirst,
        () if e.class == Class::Far => Row::FarSpawn,
        () if Some(id) == own => Row::Own,
        () if linked => Row::Linked,
        () if id == 0 => Row::NoEntity,
        () => Row::Other,
    }
}

fn one(m: &Member, pairs: &Pairs, history: &History, listed: usize) -> Found {
    let mut out = Found::default();
    let (mut kinds, mut commands) = (BTreeMap::<(Row, u32), Counts>::new(), BTreeMap::<(Row, &str), Counts>::new());
    let mut ambient = BTreeMap::<&str, Two>::new();
    let ids = pairing::ids(m.raw, pairs);
    let fates = pairing::fates(m.raw, &ids);
    let own = m.raw.sides[0].own;
    let mut lines = Vec::new();
    for (s, side) in m.raw.sides.iter().enumerate() {
        for ((e, id), &fate) in side.evs.iter().zip(&ids[s]).zip(&fates[s]) {
            match e.class {
                Class::Judged => continue,
                Class::Ambient => {
                    let kind = if e.stretch == 0 { "before the first action" } else { &m.raw.kinds[e.kind as usize] };
                    ambient.entry(kind).or_default()[s] += 1;
                    continue;
                }
                _ => {}
            }
            // An unpaired id of ours' names nothing of vanilla's: no command can be on it.
            let known = id.or((s == 0).then_some(e.id));
            let last = known.and_then(|id| history.last(s, id, side.origin + e.t));
            let row = row(e, known.unwrap_or(u64::MAX), own, last.is_some());
            out.rows.entry(row).or_default().count(s, fate);
            kinds.entry((row, e.kind)).or_default().count(s, fate);
            if let (Some(l), Row::Linked | Row::Own) = (last, row) {
                commands.entry((row, l.label)).or_default().count(s, fate);
            }
            if fate == Fate::Only {
                out.recipient_unknown += usize::from(e.unlisted && row != Row::BeforeFirst);
                if !matches!(row, Row::BeforeFirst | Row::FarSpawn) {
                    lines.push((row, s, e, known.unwrap_or(e.id), last));
                }
            }
        }
    }
    out.ambient = ambient.into_iter().map(|(k, n)| (k.to_owned(), n)).collect();
    out.more = lines.len().saturating_sub(listed);
    // Linked rows first: a stable sort by (row, time).
    lines.sort_by(|a, b| a.0.cmp(&b.0).then(a.2.t.total_cmp(&b.2.t)));
    let line = |(row, s, e, entity, last): (Row, usize, &Ev, u64, Option<&Sent>)| Line {
        only: ["vanilla", "ours"][s],
        t: e.t,
        kind: m.raw.kinds[e.kind as usize].clone(),
        entity,
        row,
        last: last.map(|l| Last { label: l.label.into(), conn: l.conn, n: l.n, age: m.raw.sides[s].origin + e.t - l.at }),
    };
    out.lines = lines.into_iter().take(listed).map(line).collect();
    let keyed = |((row, key), counts): ((Row, String), Counts)| Keyed { row, key, counts };
    let named = |((r, k), c): ((Row, u32), Counts)| ((r, m.raw.kinds[k as usize].clone()), c);
    out.kinds = kinds.into_iter().filter(|(_, c)| c.differs()).map(named).map(keyed).collect();
    out.commands = commands.into_iter().map(|((r, l), c)| keyed(((r, l.to_owned()), c))).collect();
    out
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

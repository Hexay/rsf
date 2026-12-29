//! `outside≠` as text and as report.json's `outside` sections.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use serde::Serialize;

use super::{Counts, Found, Keyed, Row};

/// A run's connections summed.
#[derive(Debug, Default, Serialize)]
pub struct Total {
    /// `only` packets on a command's target; on anything else but far spawns and what precedes the first action.
    pub linked: usize,
    pub other: usize,
    /// Packets on entities without a counterpart, in the same rows.
    pub unpaired: usize,
    pub rows: BTreeMap<Row, Counts>,
    pub recipient_unknown: usize,
    pub kinds: Vec<Keyed>,
}

pub fn total(found: &[Found]) -> Total {
    let mut t = Total::default();
    let mut kinds = BTreeMap::<(Row, &str), Counts>::new();
    for f in found {
        t.recipient_unknown += f.recipient_unknown;
        for (&row, c) in &f.rows {
            t.rows.entry(row).or_default().add(c);
        }
        for k in &f.kinds {
            kinds.entry((k.row, &k.key)).or_default().add(&k.counts);
        }
    }
    for (row, c) in &t.rows {
        let only = c.only[0] + c.only[1];
        match row {
            Row::FarSpawn | Row::BeforeFirst => continue,
            Row::Linked => t.linked += only,
            Row::Own | Row::NoEntity | Row::Other => t.other += only,
        }
        t.unpaired += c.unpaired[0] + c.unpaired[1];
    }
    t.kinds = kinds.into_iter().map(|((row, k), c)| Keyed { row, key: k.to_owned(), counts: c.clone() }).collect();
    t.kinds.sort_by_key(|k| (std::cmp::Reverse(k.counts.only[0] + k.counts.only[1]), k.row));
    t
}

fn name(r: Row) -> &'static str {
    match r {
        Row::Linked => "a command's target",
        Row::Own => "own player",
        Row::NoEntity => "no entity",
        Row::Other => "other entities",
        Row::FarSpawn => "far spawns",
        Row::BeforeFirst => "before the first action",
    }
}

fn counts(c: &Counts) -> String {
    let two = |what: &str, n: [usize; 2]| if n == [0, 0] { String::new() } else { format!(", {what} {}/{}", n[0], n[1]) };
    format!("sent {}/{}{}{}{}", c.sent[0], c.sent[1], two("only", c.only), two("shifted", c.shifted), two("unpaired", c.unpaired))
}

fn rows(s: &mut String, rows: &BTreeMap<Row, Counts>, recipient_unknown: usize) {
    for (&r, c) in rows {
        _ = writeln!(s, "  {}: {}", name(r), counts(c));
    }
    if recipient_unknown > 0 {
        _ = writeln!(s, "  only vanilla, but the tap doesn't say who got it: {recipient_unknown}");
    }
}

/// One connection's part of report.txt (`x/y`: vanilla/ours).
pub fn text(f: &Found) -> String {
    let mut s = String::from("outside every window (vanilla/ours; by kind and entity, not bytes):\n");
    rows(&mut s, &f.rows, f.recipient_unknown);
    for l in &f.lines {
        _ = write!(s, "    {:9.3} only {:7} {} on {}", l.t, l.only, l.kind, l.entity);
        if let Some(c) = &l.last {
            _ = write!(s, "; last command on it {} (conn {} #{}), {:.3}s before", c.label, c.conn, c.n, c.age);
        }
        s.push('\n');
    }
    if f.more > 0 {
        _ = writeln!(s, "    … {} more", f.more);
    }
    s
}

/// The run's part of report.txt.
pub fn total_text(t: &Total) -> String {
    let mut s = format!("\n== outside≠ {} linked, {} other, {} unpaired (judges nothing)\n", t.linked, t.other, t.unpaired);
    rows(&mut s, &t.rows, t.recipient_unknown);
    for k in t.kinds.iter().filter(|k| k.counts.only != [0, 0]).take(20) {
        _ = writeln!(s, "    {} on {}: {}", k.key, name(k.row), counts(&k.counts));
    }
    s
}

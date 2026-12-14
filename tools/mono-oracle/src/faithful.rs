//! Whether the state vanilla is about to run on is the one the vector lists: every listed node field, static and
//! argument read back from the live objects and compared (docs/oracle/BATCH.md § Read-back).

use std::collections::{BTreeSet, HashSet};

use rsf_vectors::Vector;
use rsf_vectors::reads::{self, Read};
use serde_json::{Map, Value};

use crate::graph::Graph;
use crate::mono::P;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// It holds another value.
    Differs,
    /// It couldn't be written: what is there is vanilla's default or an earlier write.
    Unwritten,
    /// Written, but it reads as null: likely right, not shown.
    Unreadable,
    /// A getter with nothing behind it to write: its value follows from other fields.
    Computed,
    /// Listed as null, holds something.
    ListedNull,
    /// Both read null, but this struct holds something ([`Graph::hidden`]).
    Hidden,
}

/// A listed value the built state doesn't hold.
#[derive(Debug, Clone)]
pub struct Gap {
    /// Index in `pre.nodes`; None for a static or an argument.
    pub node: Option<usize>,
    /// `Type.path`, `static key` or `arg name`.
    pub field: String,
    pub path: String,
    pub listed: Value,
    pub got: Value,
    pub kind: Kind,
}

/// What the build did with each path: (node index, None for a static; path).
#[derive(Default)]
pub struct Writes {
    pub done: HashSet<(Option<usize>, String)>,
    /// Getters [`Graph::set`] found no way to write.
    pub computed: HashSet<(Option<usize>, String)>,
}

impl Writes {
    fn kind(&self, node: Option<usize>, path: &str, listed: &Value, got: &Value) -> Kind {
        let key = (node, path.to_owned());
        match () {
            () if self.computed.contains(&key) => Kind::Computed,
            () if listed.is_null() => Kind::ListedNull,
            () if !self.done.contains(&key) => Kind::Unwritten,
            () if got.is_null() => Kind::Unreadable,
            () => Kind::Differs,
        }
    }
}

/// The gaps of a built `v`.
pub fn gaps(g: &mut Graph, v: &Vector, objs: &[(usize, P)], args: &Map<String, Value>, writes: &Writes) -> Vec<Gap> {
    let mut out = Vec::new();
    let gap = |node, field, path: &String, listed: &Value, got, kind| Gap { node, field, path: path.clone(), listed: listed.clone(), got, kind };
    for &(i, o) in objs {
        let n = &v.pre.nodes[i];
        for (path, listed) in &n.v {
            let got = g.get(o, path);
            let field = || format!("{}.{path}", n.ty);
            if got != *listed {
                let kind = writes.kind(Some(i), path, listed, &got);
                out.push(gap(Some(i), field(), path, listed, got, kind));
            } else if let Some(what) = listed.is_null().then(|| g.hidden(o, path)).flatten() {
                out.push(gap(Some(i), field(), path, listed, what.into(), Kind::Hidden));
            }
        }
    }
    for (key, listed) in &v.pre.s {
        let got = g.get_static(key);
        let field = format!("static {key}");
        if got != *listed {
            let kind = writes.kind(None, key, listed, &got);
            out.push(gap(None, field, key, listed, got, kind));
        }
    }
    for (name, got) in args {
        if let Some(listed) = v.args.get(name).filter(|l| *l != got) {
            out.push(gap(None, format!("arg {name}"), name, listed, got.clone(), if got.is_null() { Kind::Unreadable } else { Kind::Differs }));
        }
    }
    out
}

/// `v` made to list what vanilla ran on, where it may be: a computed getter the seed itself reproduces (not in
/// `stale`) follows the mutated fields. Returns the first gap left in a field the fn can read, which makes the input
/// unusable; every gap goes to `log` as `src, field, kind, read, listed, got`; read = yes,
/// over (only through an override on another object), any (not in the table), no.
/// `RSF_ORACLE_GAPS=log` only logs.
pub fn settle(v: &mut Vector, gaps: Vec<Gap>, stale: &BTreeSet<String>, log: &mut String) -> Option<String> {
    let mut first = None;
    for gap in gaps {
        let follows = gap.kind == Kind::Computed && !stale.contains(&gap.field);
        let read = read(v, &gap.field, &gap.path);
        let kind = if gap.kind == Kind::Computed && !follows { "Stale".into() } else { format!("{:?}", gap.kind) };
        let cut = |x: &Value| x.to_string().chars().take(80).collect::<String>();
        log.push_str(&format!("{}\t{}\t{kind}\t{read}\t{}\t{}\n", v.src, gap.field, cut(&gap.listed), cut(&gap.got)));
        match gap.node {
            Some(i) if follows => _ = v.pre.nodes[i].v.insert(gap.path, gap.got),
            _ if read == "no" => {}
            _ => first = first.or(Some(gap.field)),
        }
    }
    first.filter(|_| !only_logs())
}

/// The log's `read` column.
pub fn read(v: &Vector, field: &str, path: &str) -> &'static str {
    match reads::how(v, path) {
        _ if field.starts_with("arg ") => "yes",
        Read::Direct => "yes",
        Read::Override => "over",
        Read::Unknown => "any",
        Read::No => "no",
    }
}

pub fn only_logs() -> bool {
    std::env::var("RSF_ORACLE_GAPS").as_deref() == Ok("log")
}

/// The control for the check: `RSF_ORACLE_SKIP_SET=Type.path` leaves that field unwritten.
pub fn skipped(field: &str) -> bool {
    std::env::var("RSF_ORACLE_SKIP_SET").is_ok_and(|f| f == field)
}

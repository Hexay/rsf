//! Whether the state vanilla is about to run on is the one the vector lists: every listed node field, static and
//! argument read back from the live objects and compared (docs/oracle/BATCH.md § Read-back).

use std::collections::BTreeSet;

use rsf_vectors::{Vector, reads};
use serde_json::{Map, Value};

use crate::graph::Graph;
use crate::mono::P;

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
    /// A getter with nothing behind it to write: its value follows from other fields.
    pub computed: bool,
    /// Both read null, but this struct holds something ([`Graph::hidden`]).
    pub hidden: Option<String>,
}

/// The gaps of a built `v`. `computed` = (node, path) of getters [`Graph::set`] found no way to write.
pub fn gaps(g: &mut Graph, v: &Vector, objs: &[(usize, P)], args: &Map<String, Value>, computed: &[(usize, String)]) -> Vec<Gap> {
    let mut out = Vec::new();
    let gap = |node, field, path: &String, listed: &Value, got, computed, hidden| Gap { node, field, path: path.clone(), listed: listed.clone(), got, computed, hidden };
    for &(i, o) in objs {
        let n = &v.pre.nodes[i];
        for (path, listed) in &n.v {
            let got = g.get(o, path);
            let hidden = if listed.is_null() && got.is_null() { g.hidden(o, path) } else { None };
            if got != *listed || hidden.is_some() {
                let computed = computed.iter().any(|(c, p)| *c == i && p == path);
                out.push(gap(Some(i), format!("{}.{path}", n.ty), path, listed, got, computed, hidden));
            }
        }
    }
    for (key, listed) in &v.pre.s {
        let got = g.get_static(key);
        if got != *listed {
            out.push(gap(None, format!("static {key}"), key, listed, got, false, None));
        }
    }
    for (name, got) in args {
        if let Some(listed) = v.args.get(name).filter(|l| *l != got) {
            out.push(gap(None, format!("arg {name}"), name, listed, got.clone(), false, None));
        }
    }
    out
}

/// `v` made to list what vanilla ran on, where it may be: a computed getter the seed itself reproduces (not in
/// `stale`) follows the mutated fields. Returns the first gap left in a field the fn can read, which makes the input
/// unusable; every gap goes to `log` as `src, field, kind, yes|any|no (can the fn read it), listed, got`.
/// `RSF_ORACLE_GAPS=log` only logs.
pub fn settle(v: &mut Vector, gaps: Vec<Gap>, stale: &BTreeSet<String>, log: &mut String) -> Option<String> {
    let mut first = None;
    for gap in gaps {
        let follows = gap.computed && !stale.contains(&gap.field);
        let kind = match &gap.hidden {
            Some(_) => "hidden",
            None if follows => "computed",
            None if gap.listed.is_null() => "listed-null",
            None => "differs",
        };
        let read = match (gap.field.starts_with("arg ") || reads::can(&v.f, &gap.path), reads::known(&v.f)) {
            (false, _) => "no",
            (true, true) => "yes",
            (true, false) => "any",
        };
        let cut = |x: &str| x.chars().take(80).collect::<String>();
        let got = gap.hidden.clone().unwrap_or_else(|| gap.got.to_string());
        log.push_str(&format!("{}\t{}\t{kind}\t{read}\t{}\t{}\n", v.src, gap.field, cut(&gap.listed.to_string()), cut(&got)));
        match gap.node {
            Some(i) if follows && gap.hidden.is_none() => _ = v.pre.nodes[i].v.insert(gap.path, gap.got),
            _ if read == "no" => {}
            _ => first = first.or(Some(gap.field)),
        }
    }
    first.filter(|_| std::env::var("RSF_ORACLE_GAPS").as_deref() != Ok("log"))
}

/// The control for the check: `RSF_ORACLE_SKIP_SET=Type.path` leaves that field unwritten.
pub fn skipped(field: &str) -> bool {
    std::env::var("RSF_ORACLE_SKIP_SET").is_ok_and(|f| f == field)
}

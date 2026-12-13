//! Whether the state vanilla is about to run on is the one the vector lists: every listed node field, static and
//! argument read back from the live objects and compared (docs/oracle/BATCH.md § Read-back).

use std::collections::BTreeSet;

use rsf_vectors::Vector;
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
}

/// The gaps of a built `v`. `computed` = (node, path) of getters [`Graph::set`] found no way to write.
pub fn gaps(g: &mut Graph, v: &Vector, objs: &[(usize, P)], args: &Map<String, Value>, computed: &[(usize, String)]) -> Vec<Gap> {
    let mut out = Vec::new();
    for &(i, o) in objs {
        let n = &v.pre.nodes[i];
        for (path, listed) in &n.v {
            let got = g.get(o, path);
            if got != *listed {
                let computed = computed.iter().any(|(c, p)| *c == i && p == path);
                out.push(Gap { node: Some(i), field: format!("{}.{path}", n.ty), path: path.clone(), listed: listed.clone(), got, computed });
            }
        }
    }
    let mut flat = |field: String, path: &String, listed: &Value, got: Value| {
        if got != *listed {
            out.push(Gap { node: None, field, path: path.clone(), listed: listed.clone(), got, computed: false });
        }
    };
    for (key, listed) in &v.pre.s {
        flat(format!("static {key}"), key, listed, g.get_static(key));
    }
    for (name, got) in args {
        if let Some(listed) = v.args.get(name) {
            flat(format!("arg {name}"), name, listed, got.clone());
        }
    }
    out
}

/// `v` made to list what vanilla ran on, where it may be: a computed getter the seed itself reproduces (not in
/// `stale`) follows the mutated fields. Returns the first gap left, which makes the input unusable; every gap goes to
/// `log` as `src, field, kind, listed, got`. `RSF_ORACLE_GAPS=log` only logs.
pub fn settle(v: &mut Vector, gaps: Vec<Gap>, stale: &BTreeSet<String>, log: &mut String) -> Option<String> {
    let mut first = None;
    for gap in gaps {
        let follows = gap.computed && !stale.contains(&gap.field);
        let kind = if follows { "computed" } else if gap.listed.is_null() { "listed-null" } else { "differs" };
        let cut = |x: &Value| x.to_string().chars().take(80).collect::<String>();
        log.push_str(&format!("{}\t{}\t{kind}\t{}\t{}\n", v.src, gap.field, cut(&gap.listed), cut(&gap.got)));
        match gap.node {
            Some(i) if follows => _ = v.pre.nodes[i].v.insert(gap.path, gap.got),
            _ => first = first.or(Some(gap.field)),
        }
    }
    first.filter(|_| std::env::var("RSF_ORACLE_GAPS").as_deref() != Ok("log"))
}

/// The control for the check: `RSF_ORACLE_SKIP_SET=Type.path` leaves that field unwritten.
pub fn skipped(field: &str) -> bool {
    std::env::var("RSF_ORACLE_SKIP_SET").is_ok_and(|f| f == field)
}

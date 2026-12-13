//! The generated rows as a [`Port`]: a vector runs through the first row of its tag that can be built.

use std::collections::{HashMap, HashSet};

use rsf_vectors::Vector;
use rsf_vectors::check::{Observed, Port};
use rsf_vectors::reason;

use crate::run::{Cx, Invoker};

pub struct InvokePort {
    rows: HashMap<&'static str, Vec<&'static Invoker>>,
}

impl Default for InvokePort {
    fn default() -> Self {
        let mut rows: HashMap<&'static str, Vec<&'static Invoker>> = HashMap::new();
        for i in crate::invokers() {
            rows.entry(i.tag).or_default().push(i);
        }
        Self { rows }
    }
}

impl Port for InvokePort {
    fn run(&self, v: &Vector, _: &HashSet<String>) -> Option<Result<Observed, String>> {
        let mut why = None;
        for row in self.rows.get(v.f.as_str())? {
            match run(row, v) {
                Ok(o) => return Some(Ok(o)),
                // a row with a body says more than one without
                Err(w) => {
                    if why.is_none() || (row.call.is_ok() && w.starts_with("un")) {
                        why = Some(w);
                    }
                }
            }
        }
        why.map(Err)
    }
}

fn run(row: &Invoker, v: &Vector) -> Result<Observed, String> {
    let call = row.call.map_err(str::to_owned)?;
    let mut cx = Cx::new(v, row.params);
    call(&mut cx)?;
    let mut o = Observed { ret: cx.ret.take(), unobserved: true, ..Observed::default() };
    // what a call without a world can't show is a gap, not a fail
    if let Some(n) = v.post.nodes.iter().find(|n| n.destroyed) {
        return Err(reason::no_encoder(format!("{} killed", n.ty)));
    }
    if v.msg.is_some() {
        return Err(reason::no_encoder("ProtoBuf.Entity"));
    }
    for (i, n) in v.pre.nodes.iter().enumerate() {
        if n.save.is_some() && n.id.and_then(|id| v.post.node(id)).and_then(|p| p.save.as_ref()).is_some_and(|s| Some(s) != n.save.as_ref()) {
            o.unmodelled.push(format!("{}'s save (changed by vanilla, not observed)", n.ty));
        }
        let ours = cx.out.remove(&i).unwrap_or_default();
        let post = match (n.id, n.part()) {
            (Some(id), _) => v.post.node(id),
            (None, Some((host, at))) => v.post.part(host, at),
            (None, None) => v.post.nodes.iter().find(|p| p.id.is_none() && p.part().is_none()).filter(|_| i == 0),
        };
        for k in post.iter().flat_map(|p| &p.v).filter(|(k, x)| n.v.get(*k) != Some(*x) && !ours.contains_key(*k)).map(|(k, _)| k) {
            o.unmodelled.push(format!("{}.{k} (written by vanilla, not held by the params)", n.ty));
        }
        if ours.is_empty() {
            continue;
        }
        match (n.id, n.part()) {
            (Some(id), _) => _ = o.nodes.insert(id, ours),
            (None, Some((host, at))) => _ = o.parts.insert((host, at.to_owned()), ours),
            (None, None) if i == 0 => o.this_node = Some(ours),
            (None, None) => return Err(reason::no_encoder(format!("{} | an object with no id", n.ty))),
        }
    }
    Ok(o)
}

//! The join snapshot's order rule (docs/net/REPLAY.md § Join snapshot order): inside a connection's join
//! span, sends may interleave differently across streams, but every stream must hold the same sends in
//! vanilla's order. Generic over the send record so `sends.rs` keeps its own formatting.

use std::collections::BTreeMap;

use rsf_server::entity::rpc::{FINISH_LOADING, START_LOADING};

/// `[from, to)`: the sends strictly between the connection's first StartLoading RPC (PlayerInit) and the
/// next FinishLoading RPC (EnterGame). `None` when either is missing: the connection is judged exactly.
pub fn span<T>(s: &[T], rpc: impl Fn(&T) -> Option<u32>) -> Option<(usize, usize)> {
    let from = s.iter().position(|m| rpc(m) == Some(START_LOADING))? + 1;
    let to = from + s[from..].iter().position(|m| rpc(m) == Some(FINISH_LOADING))?;
    Some((from, to))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Missing,
    Extra,
    OutOfOrder,
}

/// A stream that parts: indexes into the span on each side (`None`: that side has no send there).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fault {
    pub stream: Option<u64>,
    pub kind: Kind,
    pub van: Option<usize>,
    pub ours: Option<usize>,
}

/// Vanilla's span `a` against ours' `b`, streams keyed by `stream` (entity id; `None` = the main stream).
/// Equal streams mean equal multisets too. Ok: how many positions differ (the sends the rule excused).
/// Err: the fault that comes first in either side's send order.
pub fn judge<T: PartialEq>(a: &[T], b: &[T], stream: impl Fn(&T) -> Option<u64>) -> Result<usize, Fault> {
    let split = |s: &[T]| {
        let mut m: BTreeMap<Option<u64>, Vec<usize>> = BTreeMap::new();
        for (i, x) in s.iter().enumerate() {
            m.entry(stream(x)).or_default().push(i);
        }
        m
    };
    let (sa, sb) = (split(a), split(b));
    let empty = Vec::new();
    let mut faults: Vec<Fault> = Vec::new();
    for key in sa.keys().chain(sb.keys().filter(|k| !sa.contains_key(*k))) {
        let (ia, ib) = (sa.get(key).unwrap_or(&empty), sb.get(key).unwrap_or(&empty));
        let Some(j) = (0..ia.len().max(ib.len())).find(|&j| ia.get(j).map(|&i| &a[i]) != ib.get(j).map(|&i| &b[i])) else { continue };
        let (va, vb) = (ia.get(j).copied(), ib.get(j).copied());
        let kind = match (va, vb) {
            (Some(x), _) if !ib.iter().any(|&i| b[i] == a[x]) => Kind::Missing,
            (_, Some(y)) if !ia.iter().any(|&i| a[i] == b[y]) => Kind::Extra,
            (Some(_), Some(_)) => Kind::OutOfOrder,
            (Some(_), None) => Kind::Missing,
            (None, _) => Kind::Extra,
        };
        faults.push(Fault { stream: *key, kind, van: va, ours: vb });
    }
    match faults.into_iter().min_by_key(|f| f.van.into_iter().chain(f.ours).min()) {
        Some(f) => Err(f),
        None => Ok((0..a.len()).filter(|&i| a[i] != b[i]).count()),
    }
}

#[cfg(test)]
#[path = "join_span_tests.rs"]
mod tests;

//! Nodes a call killed, in captures taken before the tap kept their net id (Kill drops `net`, so the
//! exit snapshot wrote `"id": null`; tools/tap ProbeState.Id now writes the entry id). [`pair`] gives
//! such a post node its pre node's id when that is the only reading:
//!
//! - same type, `destroyed`, no `at`; candidates = that type's pre nodes with an id and no post node;
//! - no pre node of the type was already dead (an id-less `destroyed` pre node, re-walked at exit);
//! - as many killed post nodes as candidates (every candidate died, so who is who doesn't matter),
//!   and in diff order they sit where those pre nodes sit among the post nodes with ids.
//!
//! A part (`at`) whose host died lost `host` the same way: it takes the one pre part of its type at
//! that path. Anything else stays unpaired and [`unpaired`] names it, so the check skips the vector.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use crate::format::{Node, Vector};

fn killed_unpaired(n: &Node) -> bool {
    n.id.is_none() && n.destroyed && n.at.is_none()
}

fn orphan_part(n: &Node) -> bool {
    n.id.is_none() && n.host.is_none() && n.at.is_some()
}

pub fn pair(v: &mut Vector) {
    let types: Vec<String> = v.post.nodes.iter().filter(|n| killed_unpaired(n)).map(|n| n.ty.clone()).collect();
    for ty in types.iter().collect::<BTreeSet<_>>() {
        pair_type(v, ty);
    }
    for i in 0..v.post.nodes.len() {
        let n = &v.post.nodes[i];
        if !orphan_part(n) {
            continue;
        }
        let mut hosts = v.pre.nodes.iter().filter(|p| p.ty == n.ty && p.at == n.at).filter_map(|p| p.host);
        if let (Some(h), None) = (hosts.next(), hosts.next()) {
            v.post.nodes[i].host = Some(h);
        }
    }
}

fn pair_type(v: &mut Vector, ty: &str) {
    if v.pre.nodes.iter().any(|p| p.ty == ty && p.id.is_none() && p.destroyed) {
        return;
    }
    let in_post: HashSet<u64> = v.post.nodes.iter().filter_map(|n| n.id).collect();
    let cand: Vec<(usize, u64)> =
        v.pre.nodes.iter().enumerate().filter(|(_, p)| p.ty == ty).filter_map(|(i, p)| Some((i, p.id?))).filter(|(_, id)| !in_post.contains(id)).collect();
    let killed: Vec<usize> = v.post.nodes.iter().enumerate().filter(|(_, n)| n.ty == ty && killed_unpaired(n)).map(|(i, _)| i).collect();
    if killed.len() != cand.len() {
        return;
    }
    let pre_at = |id: u64| v.pre.nodes.iter().position(|p| p.id == Some(id));
    let mut order: Vec<usize> = Vec::new();
    let mut next = killed.iter().zip(&cand).peekable();
    for (i, n) in v.post.nodes.iter().enumerate() {
        if let Some((_, (at, _))) = next.next_if(|(k, _)| **k == i) {
            order.push(*at);
        } else if let Some(at) = n.id.and_then(pre_at) {
            order.push(at);
        }
    }
    if order.windows(2).any(|w| w[0] >= w[1]) {
        return;
    }
    for (k, (_, id)) in killed.iter().zip(&cand) {
        v.post.nodes[*k].id = Some(*id);
    }
}

/// Post nodes [`pair`] could not place: a node the call killed whose id is unknown.
pub fn unpaired(v: &Vector) -> Option<String> {
    // id-less pre nodes were dead (or hostless) before the call; exit re-walks them unchanged
    let key = |n: &Node| (n.ty.clone(), n.at.clone());
    let mut before: BTreeMap<(String, Option<String>), usize> = BTreeMap::new();
    for p in v.pre.nodes.iter().filter(|p| (p.destroyed && p.at.is_none() && p.id.is_none()) || orphan_part(p)) {
        *before.entry(key(p)).or_default() += 1;
    }
    let mut left: Vec<String> = Vec::new();
    for n in v.post.nodes.iter().filter(|n| killed_unpaired(n) || orphan_part(n)) {
        match before.get_mut(&key(n)) {
            Some(c) if *c > 0 => *c -= 1,
            _ => left.push(n.ty.clone()),
        }
    }
    (!left.is_empty()).then(|| format!("killed node without id: {}", left.join(", ")))
}

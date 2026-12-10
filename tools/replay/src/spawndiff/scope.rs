//! A det run's spawn streams cut down to a subject (the entities a script touches): the seed ids and
//! the bot players grown
//! by vanilla's parent links both ways, vanilla's ids kept, and ours' takes kept where the whole
//! streams' alignment pairs them with a kept vanilla id. Under a boot id shift that compares the
//! subject under vanilla's ids.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use capdiff::names::Names;

use super::align::{Op, align_split};
use super::first::{First, firsts_on};
use super::stream::{self, Label, Stream};

pub struct Subject {
    /// Vanilla ids: the seed, their descendants and their ancestors.
    pub ids: HashSet<u64>,
    /// Vanilla id → ours' (save records keep theirs).
    pub ours: HashMap<u64, u64>,
    pub prefabs: HashSet<u32>,
    /// The spawn streams' firsts on the subject alone.
    pub firsts: Vec<First>,
}

pub fn subject(vanilla: &Path, ours: &Path, offset: i64, tol: f32, pool: &Names, seed: &HashSet<u64>) -> Result<Subject, String> {
    let a = stream::load(vanilla, 0, i64::MAX)?;
    let b = stream::load(ours, offset, i64::MAX)?;
    let mut seed = seed.clone();
    seed.extend(bots(&a));
    let ids = grow(&a, &seed);
    let mut map: HashMap<u64, u64> = a.loads.keys().filter(|id| b.loads.contains_key(id)).map(|&id| (id, id)).collect();
    let (mut missing, mut extra) = (Vec::new(), Vec::new());
    for o in align_split(&a.takes, &b.takes) {
        match o {
            Op::Pair(i, j) => _ = map.insert(a.takes[i].id, b.takes[j].id),
            Op::Missing(i) => missing.push(i),
            Op::Extra(j) => extra.push(j),
        }
    }
    // a boot id shift can leave a subject take unaligned: pair it with ours' same-frame same-label one
    for i in missing.into_iter().filter(|&i| ids.contains(&a.takes[i].id)) {
        let t = &a.takes[i];
        if let Some(k) = extra.iter().position(|&j| b.takes[j].frame == t.frame && b.takes[j].label == t.label) {
            map.insert(t.id, b.takes[extra.remove(k)].id);
        }
    }
    let ours_ids: HashSet<u64> = ids.iter().filter_map(|v| map.get(v)).copied().collect();
    let prefabs = a
        .takes
        .iter()
        .filter(|t| ids.contains(&t.id))
        .filter_map(|t| if let Label::Entity(p) = t.label { Some(p) } else { None })
        .chain(a.loads.iter().filter(|(id, _)| ids.contains(id)).map(|(_, &p)| p))
        .collect();
    let firsts = firsts_on(&cut(&a, &ids), &cut(&b, &ours_ids), tol, pool);
    Ok(Subject { ids, ours: map, prefabs, firsts })
}

/// The players spawned during the run: the bots (sleepers are save records, NPCs other prefabs).
fn bots(a: &Stream) -> impl Iterator<Item = u64> + '_ {
    a.takes.iter().filter(|t| matches!(t.label, Label::Entity(p) if a.names.get(&p).is_some_and(|n| n == "player"))).map(|t| t.id)
}

/// `seed` plus every descendant (spawn parent or later reparent) and every ancestor of those.
fn grow(a: &Stream, seed: &HashSet<u64>) -> HashSet<u64> {
    let mut parent_of: HashMap<u64, u64> = a.takes.iter().filter(|t| t.parent != 0).map(|t| (t.id, t.parent)).collect();
    let mut children: HashMap<u64, Vec<u64>> = HashMap::new();
    for (&c, &p) in &parent_of {
        children.entry(p).or_default().push(c);
    }
    for r in &a.reparents {
        children.entry(r.parent).or_default().push(r.id);
        parent_of.entry(r.id).or_insert(r.parent);
    }
    let mut ids: HashSet<u64> = seed.clone();
    let mut todo: Vec<u64> = seed.iter().copied().collect();
    while let Some(id) = todo.pop() {
        for &c in children.get(&id).into_iter().flatten() {
            if ids.insert(c) {
                todo.push(c);
            }
        }
    }
    let mut up: Vec<u64> = ids.iter().filter_map(|id| parent_of.get(id)).copied().collect();
    while let Some(p) = up.pop() {
        if p != 0 && ids.insert(p) {
            up.extend(parent_of.get(&p));
        }
    }
    ids
}

fn cut(s: &Stream, keep: &HashSet<u64>) -> Stream {
    Stream {
        takes: s.takes.iter().filter(|t| keep.contains(&t.id)).cloned().collect(),
        loads: s.loads.iter().filter(|(id, _)| keep.contains(id)).map(|(&k, &v)| (k, v)).collect(),
        kills: s.kills.iter().filter(|k| keep.contains(&k.id)).cloned().collect(),
        reparents: s.reparents.iter().filter(|r| keep.contains(&r.id)).cloned().collect(),
        parent_events: s.parent_events,
        names: s.names.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::super::stream::{Reparent, Take};
    use super::*;

    fn take(id: u64, parent: u64) -> Take {
        Take { id, frame: 1, label: Label::Entity(7), what: String::new(), site: String::new(), pos: None, parent }
    }

    #[test]
    fn the_subject_grows_to_descendants_and_their_ancestors_only() {
        // 1 ← 2 ← 3; 4 reparented under 2 later; 5 unrelated; 6 a sibling of 1 under 9
        let a = Stream {
            takes: vec![take(9, 0), take(1, 9), take(2, 1), take(3, 2), take(4, 0), take(5, 0), take(6, 9)],
            reparents: vec![Reparent { frame: 3, id: 4, parent: 2 }],
            ..Stream::default()
        };
        let got = grow(&a, &HashSet::from([2]));
        assert_eq!(got, HashSet::from([1, 2, 3, 4, 9]));
    }
}


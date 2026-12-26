//! `replay fields --values <run dir>…`: the field values of the entity messages both sides sent one viewer, the
//! n-th against the n-th, vanilla's net and item ids read as ours'. docs/net/replay/NIGHTLY.md § Fields.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use capdiff::names::Names;
use rsf_net::Packet;
use rsf_proto::generated::protobuf::Entity;

use super::paths;
use crate::paired::{Run, Viewer, read_json, unmeasurable};

pub const HEAD: &str = "viewer\tprefab\tpath\tdiffer\tby_id\tpairs\texample\tvanilla\tours";

type Leaves = BTreeMap<String, Vec<String>>;

#[derive(Default)]
pub struct Sent {
    prefab: u32,
    own: bool,
    messages: Vec<Leaves>,
}

/// (vanilla id, viewer) → its messages.
type Side = BTreeMap<(u64, Viewer), Sent>;

/// Vanilla's id → ours', both as printed.
type Ids = HashMap<String, String>;

#[derive(Default)]
pub struct Row {
    differ: usize,
    /// Unequal as sent, equal once vanilla's ids are read as ours'. On a path that holds no id, a hidden difference.
    by_id: usize,
    pairs: usize,
    /// The first difference, without one the first `by_id`: `id#n`, vanilla's values, ours'.
    example: [String; 3],
}

/// (own viewer, prefab, path) → its differences.
type Rows = BTreeMap<(bool, u32, String), Row>;

/// The table's lines for one run dir.
pub fn lines(dir: &Path, names: &Names) -> Result<Vec<String>, String> {
    if let Some(why) = unmeasurable(dir) {
        return Err(why);
    }
    let run = Run::load(dir)?;
    let (mut vanilla, mut ours) = (Side::new(), Side::new());
    run.each_vanilla(|p, to| take(p, to, |id| run.pairs.ours(id).map(|_| id), &mut vanilla))?;
    run.each_ours(|p, to| take(p, to, |id| run.pairs.vanilla(id), &mut ours))?;
    Ok(table(&compare(&vanilla, &ours, &ids(dir)?), names))
}

fn ids(dir: &Path) -> Result<Ids, String> {
    let map = read_json(&dir.join("idmap.json"))?;
    let of = |k: &str| map[k].as_object().into_iter().flatten().map(|(v, o)| (v.clone(), o.to_string())).collect::<Vec<_>>();
    Ok([of("net"), of("uid")].concat().into_iter().collect())
}

fn take(p: &Packet, to: &[Viewer], id: impl Fn(u64) -> Option<u64>, side: &mut Side) {
    let Packet::Entities(e) = p else { return };
    if !to.is_empty() {
        take_entity(&e.entity, to, id, side);
    }
}

pub fn take_entity(e: &Entity, to: &[Viewer], id: impl Fn(u64) -> Option<u64>, side: &mut Side) {
    let Some(n) = e.base_networkable.as_deref() else { return };
    let Some(id) = id(n.uid.0) else { return };
    let user = e.base_player.as_deref().map(|p| p.userid);
    let mut leaves = Leaves::new();
    for (path, value) in paths::leaves(e) {
        leaves.entry(path).or_default().push(value);
    }
    for &viewer in to {
        let sent = side.entry((id, viewer)).or_default();
        (sent.prefab, sent.own) = (n.prefab_id, user == Some(viewer.userid));
        sent.messages.push(leaves.clone());
    }
}

/// Another number of sends is a row of its own, `(sends)`: from there on the pairs may be shifted.
pub fn compare(vanilla: &Side, ours: &Side, ids: &Ids) -> Rows {
    let mut rows = Rows::new();
    for (k, v) in vanilla {
        let Some(o) = ours.get(k).filter(|o| o.prefab == v.prefab) else { continue };
        let mut note = |path: &str, at: String, a: &[String], b: &[String]| {
            let row = rows.entry((v.own, v.prefab, path.to_owned())).or_default();
            row.pairs += 1;
            if a == b {
                return;
            }
            let by_id = same_ids(a, b, ids);
            if row.differ == 0 && (row.by_id == 0 || !by_id) {
                row.example = [at, a.join(","), b.join(",")];
            }
            *if by_id { &mut row.by_id } else { &mut row.differ } += 1;
        };
        let sends = [v, o].map(|s| [s.messages.len().to_string()]);
        note("(sends)", k.0.to_string(), &sends[0], &sends[1]);
        for (i, (a, b)) in v.messages.iter().zip(&o.messages).enumerate() {
            let only_ours = b.keys().filter(|p| !a.contains_key(*p));
            for path in a.keys().chain(only_ours) {
                let of = |m: &Leaves| m.get(path).cloned().unwrap_or_default();
                note(path, format!("{}#{i}", k.0), &of(a), &of(b));
            }
        }
    }
    rows
}

fn same_ids(vanilla: &[String], ours: &[String], ids: &Ids) -> bool {
    vanilla.len() == ours.len() && vanilla.iter().zip(ours).all(|(v, o)| v == o || ids.get(v) == Some(o))
}

pub fn table(rows: &Rows, names: &Names) -> Vec<String> {
    let line = |((own, prefab, path), r): (&(bool, u32, String), &Row)| {
        let viewer = if *own { "own" } else { "other" };
        let [at, v, o] = &r.example;
        format!("{viewer}\t{}\t{path}\t{}\t{}\t{}\t{at}\t{v}\t{o}\n", names.get(*prefab), r.differ, r.by_id, r.pairs)
    };
    rows.iter().filter(|(_, r)| r.differ + r.by_id > 0).map(line).collect()
}

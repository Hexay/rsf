//! Paired spawns' parent and position. Vanilla's parent goes through the id map (paired takes;
//! an id nothing paired is a save record, the same on both sides). Parents compare at the end of
//! the spawn's frame (vanilla's `SetParent` after `Spawn`, e.g. NPCSpawner.attachToParent, only
//! shows in `parent` events), roots' positions beyond `--pos-tol` metres (vanilla's at `Spawn`,
//! ours' at the end of the frame), then later reparents.

use std::collections::{BTreeMap, HashMap};

use serde_json::{Value, json};

use super::align::Op;
use super::report::{Namer, SHOW};
use super::stream::{Label, Stream};

pub struct Found {
    pub text: String,
    pub json: Value,
    pub clean: bool,
}

/// One paired take's divergence: (frame, label, line).
type Hit = (i64, String, String);

pub fn compare(ops: &[Op], moved: &[(usize, usize)], a: &Stream, b: &Stream, n: &Namer, tol: f32) -> Found {
    let pairs: Vec<(usize, usize)> = ops.iter().filter_map(|o| if let Op::Pair(i, j) = *o { Some((i, j)) } else { None }).chain(moved.iter().copied()).collect();
    let idmap: HashMap<u64, u64> = pairs.iter().map(|&(i, j)| (a.takes[i].id, b.takes[j].id)).collect();
    let map = |id: u64| idmap.get(&id).copied().unwrap_or(id);
    let (name_a, name_b) = (labels(a, n), labels(b, n));
    let on = |id: u64, names: &HashMap<u64, String>| match id {
        0 => "on 0".to_owned(),
        _ => format!("on {id} {}", names.get(&id).map_or("?", String::as_str)),
    };
    let (mut parent, mut unconfirmed, mut pos, mut reparent) = (Vec::<Hit>::new(), Vec::<Hit>::new(), Vec::<Hit>::new(), Vec::<Hit>::new());
    let (mut near, mut max_ulps) = (0usize, 0u32);
    let rep_a = reparents(a, map);
    let rep_b = reparents(b, |p| p);
    for &(i, j) in &pairs {
        let (ta, tb) = (&a.takes[i], &b.takes[j]);
        if !matches!(ta.label, Label::Entity(_)) {
            continue;
        }
        let label = n.label(ta);
        let head = format!("f{} {label} vanilla {} {} / ours {} {}", ta.frame, ta.id, on(ta.parent, &name_a), tb.id, on(tb.parent, &name_b));
        match (ta.parent, tb.parent) {
            (0, 0) => {}
            (pa, pb) if pa != 0 && map(pa) == pb => {}
            (0, _) if !a.parent_events => unconfirmed.push((ta.frame, label.clone(), head)),
            (0, _) => parent.push((ta.frame, label.clone(), format!("parented only in ours: {head}"))),
            (_, 0) => parent.push((ta.frame, label.clone(), format!("unparented in ours: {head}"))),
            _ => parent.push((ta.frame, label.clone(), format!("other parent: {head}"))),
        }
        // a child's world position at spawn follows its (often moving) parent: roots only
        if let (Some(pa), Some(pb), 0, 0) = (ta.pos, tb.pos, ta.parent, tb.parent) {
            let d = (0..3).map(|k| (pa[k] - pb[k]).powi(2)).sum::<f32>().sqrt();
            let ulps = (0..3).map(|k| ulps(pa[k], pb[k])).max().unwrap_or(0);
            if d > tol || d.is_nan() {
                let line = format!("f{} {label} id {}/{} vanilla {} / ours {} ({d:.3} m)", ta.frame, ta.id, tb.id, xyz(pa), xyz(pb));
                pos.push((ta.frame, label.clone(), line));
            } else if ulps > 0 {
                near += 1;
                max_ulps = max_ulps.max(ulps);
            }
        }
        if a.parent_events && b.parent_events {
            let (va, vb) = (rep_a.get(&ta.id).map_or(&[][..], Vec::as_slice), rep_b.get(&tb.id).map_or(&[][..], Vec::as_slice));
            if let Some(k) = (0..va.len().max(vb.len())).find(|&k| va.get(k) != vb.get(k)) {
                let show = |v: &[(i64, u64)]| v.get(k).map_or("none".to_owned(), |r| format!("f{} on {}", r.0, r.1));
                let f = va.get(k).or(vb.get(k)).map_or(ta.frame, |r| r.0);
                reparent.push((f, label.clone(), format!("{label} vanilla {} / ours {}: reparent #{k} vanilla {} / ours {}", ta.id, tb.id, show(va), show(vb))));
            }
        }
    }
    let mut text = String::new();
    let mut json = serde_json::Map::new();
    let pos_title = format!("positions beyond {tol} m");
    let sections: [(&str, &str, &mut Vec<Hit>); 4] = [
        ("parent", "parent mismatches (end of spawn frame)", &mut parent),
        ("parent_unconfirmed", "parented only in ours, unconfirmed (vanilla capture has no parent events)", &mut unconfirmed),
        ("pos", &pos_title, &mut pos),
        ("reparent", "reparent mismatches", &mut reparent),
    ];
    for (key, title, hits) in sections {
        json.insert(key.into(), section(title, hits, &mut text));
    }
    if near > 0 {
        text += &format!("positions within tolerance but not bit-equal: {near} (max {max_ulps} ulps)\n");
    }
    json.insert("pos_near".into(), json!({ "count": near, "max_ulps": max_ulps }));
    let clean = parent.is_empty() && pos.is_empty() && reparent.is_empty();
    Found { text, json: Value::Object(json), clean }
}

/// Text (count, first few by frame, tally by label) and JSON of one kind of divergence.
fn section(title: &str, hits: &mut [Hit], text: &mut String) -> Value {
    if hits.is_empty() {
        return json!({ "count": 0 });
    }
    hits.sort_by_key(|h| h.0);
    *text += &format!("{title}: {}; first {}\n", hits.len(), hits[0].2);
    for h in hits.iter().skip(1).take(SHOW / 2) {
        *text += &format!("  then {}\n", h.2);
    }
    let mut by: BTreeMap<&str, usize> = BTreeMap::new();
    hits.iter().for_each(|h| *by.entry(h.1.as_str()).or_default() += 1);
    let mut v: Vec<_> = by.into_iter().collect();
    v.sort_by(|x, y| y.1.cmp(&x.1).then(x.0.cmp(y.0)));
    let list: Vec<String> = v.iter().take(SHOW).map(|(k, c)| format!("{c}× {k}")).collect();
    *text += &format!("  by label: {}\n", list.join(", "));
    json!({ "count": hits.len(), "frame": hits[0].0, "first": hits[0].2, "by_label": v.iter().map(|(k, c)| json!([k, c])).collect::<Vec<_>>() })
}

/// Entity ids to labels: spawned takes and save records.
fn labels(s: &Stream, n: &Namer) -> HashMap<u64, String> {
    let mut m: HashMap<u64, String> = s.loads.iter().map(|(&id, &p)| (id, n.prefab(p))).collect();
    m.extend(s.takes.iter().filter(|t| matches!(t.label, Label::Entity(_))).map(|t| (t.id, n.label(t))));
    m
}

/// Each entity's later `parent` events, in order, the parent id mapped to ours.
fn reparents(s: &Stream, map: impl Fn(u64) -> u64) -> HashMap<u64, Vec<(i64, u64)>> {
    let mut m: HashMap<u64, Vec<(i64, u64)>> = HashMap::new();
    for r in &s.reparents {
        m.entry(r.id).or_default().push((r.frame, if r.parent == 0 { 0 } else { map(r.parent) }));
    }
    m
}

fn xyz(p: [f32; 3]) -> String {
    format!("{},{},{}", p[0], p[1], p[2])
}

/// Distance in representable floats (sign-magnitude bits to a monotonic integer line).
pub fn ulps(x: f32, y: f32) -> u32 {
    let key = |v: f32| {
        let b = v.to_bits() as i64;
        if b & 0x8000_0000 != 0 { -(b & 0x7fff_ffff) } else { b }
    };
    (key(x) - key(y)).unsigned_abs().min(u32::MAX as u64) as u32
}

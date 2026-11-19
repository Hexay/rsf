//! spawndiff's text and JSON: the first divergence, ours' id drift, missing/extra by label, loads
//! and kills.

use std::collections::{BTreeMap, HashMap, HashSet};

use capdiff::names::Names;
use serde_json::{Value, json};

use super::align::{Op, align_split, moved};
use super::stream::{Label, Stream, Take};

pub(super) const SHOW: usize = 12;

pub(super) struct Namer<'a> {
    vanilla: &'a HashMap<u32, String>,
    pool: &'a Names,
}

impl<'a> Namer<'a> {
    pub(super) fn new(vanilla: &'a HashMap<u32, String>, pool: &'a Names) -> Self {
        Namer { vanilla, pool }
    }

    pub(super) fn label(&self, t: &Take) -> String {
        match t.label {
            Label::Entity(p) => self.prefab(p),
            Label::Other if !t.what.is_empty() => t.what.clone(),
            Label::Other => "non-entity".into(),
        }
    }

    pub(super) fn prefab(&self, p: u32) -> String {
        self.vanilla.get(&p).cloned().unwrap_or_else(|| {
            let path = self.pool.get(p);
            path.rsplit('/').next().unwrap_or(&path).trim_end_matches(".prefab").to_owned()
        })
    }

    pub(super) fn take(&self, t: &Take) -> String {
        let pos = t.pos.map_or(String::new(), |p| format!(" @{:.1},{:.1},{:.1}", p[0], p[1], p[2]));
        let parent = if t.parent == 0 { String::new() } else { format!(" on {}", t.parent) };
        format!("f{} id {} {}{pos}{parent} ({})", t.frame, t.id, self.label(t), site(&t.site))
    }
}

/// Vanilla's managed callers without Harmony's wrappers, at most 3; ours' file:line as is.
fn site(s: &str) -> String {
    let parts: Vec<&str> = s.split(" < ").filter(|p| !p.starts_with("DynamicMethodDefinition.")).take(3).collect();
    parts.join(" < ")
}

/// `tol`: metres a paired spawn's position may be off (lineage.rs).
pub fn render(a: &Stream, b: &Stream, pool: &Names, tol: f32) -> (String, Value, bool) {
    let n = Namer { vanilla: &a.names, pool };
    let ops = align_split(&a.takes, &b.takes);
    let moved = moved(&ops, &a.takes, &b.takes);
    let moved_a: HashMap<usize, usize> = moved.iter().copied().collect();
    let moved_b: HashSet<usize> = moved.iter().map(|m| m.1).collect();
    let mut text = format!(
        "takes: vanilla {} / ours {}; save records: vanilla {} / ours {}; kills: vanilla {} / ours {}\n",
        a.takes.len(),
        b.takes.len(),
        a.loads.len(),
        b.loads.len(),
        a.kills.len(),
        b.kills.len()
    );
    let describe = |o: &Op| match *o {
        Op::Missing(i) if moved_a.contains_key(&i) => {
            let j = moved_a[&i];
            (format!("out of order: vanilla {} — ours took it as id {}", n.take(&a.takes[i]), b.takes[j].id), json!({ "kind": "moved", "vanilla": a.takes[i].id, "ours": b.takes[j].id, "frame": a.takes[i].frame, "label": n.label(&a.takes[i]) }))
        }
        Op::Missing(i) => (format!("missing in ours: vanilla {}", n.take(&a.takes[i])), json!({ "kind": "missing", "vanilla": a.takes[i].id, "frame": a.takes[i].frame, "label": n.label(&a.takes[i]) })),
        Op::Extra(j) => (format!("extra in ours: {}", n.take(&b.takes[j])), json!({ "kind": "extra", "ours": b.takes[j].id, "frame": b.takes[j].frame, "label": n.label(&b.takes[j]) })),
        Op::Pair(..) => unreachable!(),
    };
    let frame_of = |o: &Op| match *o {
        Op::Missing(i) | Op::Pair(i, _) => a.takes[i].frame,
        Op::Extra(j) => b.takes[j].frame,
    };
    let unpaired = |o: &&Op| !matches!(o, Op::Pair(..));
    let first = ops.iter().find(unpaired).map(describe);
    let first_live = ops.iter().filter(unpaired).find(|o| frame_of(o) >= 0).map(describe);
    for (title, d) in [("first divergence", &first), ("first after boot", &first_live)] {
        text += &format!("{title}: {}\n", d.as_ref().map_or("none", |d| d.0.as_str()));
    }
    for o in ops.iter().filter(unpaired).filter(|o| frame_of(o) >= 0).skip(1).take(SHOW) {
        text += &format!("  then {}\n", describe(o).0);
    }
    let drift = drift(&ops, a, b, &n, &mut text);
    let (missing, extra) = tally(&ops, a, b, &n, &moved_a, &moved_b);
    for (title, m) in [("missing in ours", &missing), ("extra in ours", &extra)] {
        if !m.is_empty() {
            let mut v: Vec<_> = m.iter().collect();
            v.sort_by(|x, y| y.1.cmp(x.1).then(x.0.cmp(y.0)));
            let list: Vec<String> = v.iter().take(SHOW).map(|(k, c)| format!("{c}× {k}")).collect();
            text += &format!("{title} by label: {}\n", list.join(", "));
        }
    }
    let loads = loads(a, b, &n, &mut text);
    let kills = kills(a, b, &n, &mut text);
    let lineage = super::lineage::compare(&ops, &moved, a, b, &n, tol);
    text += &lineage.text;
    let clean = first.is_none() && loads && kills && lineage.clean;
    let json = json!({
        "lineage": lineage.json,
        "first": first.map(|f| f.1),
        "first_after_boot": first_live.map(|f| f.1),
        "drift": drift,
        "missing": missing,
        "extra": extra,
        "moved": moved.len(),
        "clean": clean,
    });
    (text, json, clean)
}

/// Where `ours id - vanilla id` over paired takes changes (the first `SHOW`).
fn drift(ops: &[Op], a: &Stream, b: &Stream, n: &Namer, text: &mut String) -> Value {
    let mut out = Vec::new();
    let mut last = 0i64;
    for op in ops {
        let Op::Pair(i, j) = *op else { continue };
        let d = b.takes[j].id as i64 - a.takes[i].id as i64;
        if d != last {
            if out.len() < SHOW {
                *text += &format!("drift {d:+} from vanilla {} (ours {})\n", n.take(&a.takes[i]), site(&b.takes[j].site));
            }
            out.push(json!({ "vanilla": a.takes[i].id, "ours": b.takes[j].id, "frame": a.takes[i].frame, "label": n.label(&a.takes[i]) }));
            last = d;
        }
    }
    Value::Array(out)
}

fn tally(ops: &[Op], a: &Stream, b: &Stream, n: &Namer, moved_a: &HashMap<usize, usize>, moved_b: &HashSet<usize>) -> (BTreeMap<String, usize>, BTreeMap<String, usize>) {
    let (mut missing, mut extra) = (BTreeMap::new(), BTreeMap::new());
    for op in ops {
        match *op {
            Op::Missing(i) if !moved_a.contains_key(&i) => *missing.entry(n.label(&a.takes[i])).or_default() += 1,
            Op::Extra(j) if !moved_b.contains(&j) => *extra.entry(n.label(&b.takes[j])).or_default() += 1,
            _ => {}
        }
    }
    (missing, extra)
}

/// Save records one side spawned under an id the other didn't (or under another prefab).
fn loads(a: &Stream, b: &Stream, n: &Namer, text: &mut String) -> bool {
    let mut only_a: Vec<_> = a.loads.iter().filter(|(id, p)| b.loads.get(id) != Some(p)).collect();
    let mut only_b: Vec<_> = b.loads.iter().filter(|(id, p)| a.loads.get(id) != Some(p)).collect();
    only_a.sort();
    only_b.sort();
    for (title, v) in [("save records only vanilla spawned", &only_a), ("save records only ours spawned", &only_b)] {
        if !v.is_empty() {
            let list: Vec<String> = v.iter().take(SHOW).map(|(id, p)| format!("{id} {}", n.prefab(**p))).collect();
            *text += &format!("{title} ({}): {}\n", v.len(), list.join(", "));
        }
    }
    only_a.is_empty() && only_b.is_empty()
}

/// Kills per prefab and frame (ids drift, so not by id).
fn kills(a: &Stream, b: &Stream, n: &Namer, text: &mut String) -> bool {
    let count = |s: &Stream| {
        let mut m: BTreeMap<(i64, u32), usize> = BTreeMap::new();
        s.kills.iter().for_each(|k| *m.entry((k.frame, k.prefab)).or_default() += 1);
        m
    };
    let (ka, kb) = (count(a), count(b));
    let keys: std::collections::BTreeSet<_> = ka.keys().chain(kb.keys()).collect();
    let diff: Vec<String> = keys
        .into_iter()
        .filter(|k| ka.get(k) != kb.get(k))
        .take(SHOW)
        .map(|k| format!("f{} {} {}/{}", k.0, n.prefab(k.1), ka.get(k).unwrap_or(&0), kb.get(k).unwrap_or(&0)))
        .collect();
    if !diff.is_empty() {
        *text += &format!("kills differing (frame prefab vanilla/ours): {}\n", diff.join(", "));
    }
    diff.is_empty()
}

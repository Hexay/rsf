//! The world check's NPC pose scores: ours' poses against vanilla's
//! `BaseEntity.NetworkPositionTick <Type>` rows in det-invokes.txt (`@x,y,z` hex bits), paired by
//! (det frame, net id). Scientist2 ids pair by spawn pose: vanilla's spawn-frame
//! `SendGlobalNetworkUpdate` row against ours' attach pose (the save's later ids can be offset);
//! the other types' ids pair 1:1 (poses: `npc::poses::record_due`).

use std::collections::{BTreeMap, HashMap};

use crate::npc::poses::TickPoses;
use crate::npc::sci2::Sci2Poses;

type Key = (u64, u64);
type Row = (u64, u64, [f32; 3]);

/// Gen1 NPC types and live Gen2 animals with a per-type report (ids after vanilla's f2003 train
/// spawn are 12 above ours: the SpawnHandler animals score as missing until vehicles ports it).
const GEN1: [&str; 10] = ["ScarecrowNPC", "ScientistNPC", "TunnelDweller", "UnderwaterDweller", "Rabbit", "Squirrel", "Crabs", "Bear", "Boar", "PolarBear"];

/// `method`'s `ty` rows: (frame, id, position).
fn rows(text: &str, method: &str, ty: &str) -> Vec<Row> {
    let pat = format!(" {method} {ty} ");
    let mut out = Vec::new();
    for l in text.lines().filter(|l| l.contains(&pat)) {
        let w: Vec<&str> = l.split_whitespace().collect();
        let (Some(f), Some(id), Some((_, at))) = (w[0].parse().ok(), w.get(6).and_then(|s| s.parse().ok()), l.rsplit_once('@')) else { continue };
        let b: Vec<f32> = at.split(',').filter_map(|h| u32::from_str_radix(h, 16).ok()).map(f32::from_bits).collect();
        if let [x, y, z] = b[..] {
            out.push((f, id, [x, y, z]));
        }
    }
    out
}

fn d2(a: [f32; 3], b: [f32; 3]) -> f32 {
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum()
}

/// Ours' net id → vanilla's: nearest spawn pose within 0.5 m.
fn pair_ids(want: &[Row], ours: &[(u64, [f32; 3])]) -> HashMap<u64, u64> {
    let mut out = HashMap::new();
    for &(oid, op) in ours {
        let best = want.iter().map(|&(_, vid, vp)| (vid, d2(vp, op))).min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((vid, _)) = best.filter(|b| b.1 <= 0.25) {
            out.insert(oid, vid);
        }
    }
    out
}

#[derive(Debug, Default)]
pub struct Score {
    pub rows: usize,
    pub missing: usize,
    pub exact: usize,
    pub cm: usize,
    pub dm: usize,
    pub m: usize,
}

/// The tally at frame offset `k` (ours' frame = vanilla's + k), and each NPC's first frame more
/// than 1 cm off.
fn tally(want: &HashMap<Key, [f32; 3]>, ours: &HashMap<Key, [f32; 3]>, k: i64) -> (Score, BTreeMap<u64, u64>) {
    let (mut s, mut first) = (Score { rows: want.len(), ..Score::default() }, BTreeMap::new());
    for (&(f, id), v) in want {
        let Some(o) = ours.get(&(f.saturating_add_signed(k), id)) else {
            s.missing += 1;
            continue;
        };
        let d = d2(*v, *o).sqrt();
        s.exact += usize::from(v.map(f32::to_bits) == o.map(f32::to_bits));
        s.cm += usize::from(d <= 0.01);
        s.dm += usize::from(d <= 0.1);
        s.m += usize::from(d <= 1.0);
        if d > 0.01 {
            let e = first.entry(id).or_insert(f);
            *e = (*e).min(f);
        }
    }
    (s, first)
}

/// Scientist2's score (spawn-pose id pairing); prints as [`score`].
pub fn report(dir: &std::path::Path, ours: &Sci2Poses) -> Score {
    let text = std::fs::read_to_string(dir.join("det-invokes.txt")).unwrap_or_default();
    let ids = pair_ids(&rows(&text, "BaseNetworkable.SendGlobalNetworkUpdate", "ScientistNPC2"), &ours.spawns);
    println!("scientist2: {} of ours' {} paired by spawn pose", ids.len(), ours.spawns.len());
    let lone: Vec<_> = ours.spawns.iter().filter(|s| !ids.contains_key(&s.0)).collect();
    println!("scientist2 unpaired spawns (ours id, pose): {lone:?}");
    let ticks: Vec<Row> = ours.ticks.iter().filter_map(|&(f, id, p)| Some((f, *ids.get(&id)?, p))).collect();
    score(&text, "ScientistNPC2", "scientist2", &ticks, |id| ids.values().any(|v| *v == id))
}

/// Each Gen1 type's score from ours' NetworkPositionTick poses (ids 1:1).
pub fn report_gen1(dir: &std::path::Path, ours: &TickPoses) {
    let text = std::fs::read_to_string(dir.join("det-invokes.txt")).unwrap_or_default();
    // NetworkPositionTick runs per type and Gen1 id up to ours' last frame (vanilla / ours): the
    // invoke jitter draws' census
    let last = ours.0.values().flatten().map(|r| r.0).max().unwrap_or(0);
    let mut runs: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    let mut ids: BTreeMap<(&str, u64), (usize, usize)> = BTreeMap::new();
    for l in text.lines().filter(|l| l.contains(" BaseEntity.NetworkPositionTick ")) {
        let w: Vec<&str> = l.split_whitespace().collect();
        let (Some(f), Some(&ty), Some(id)) = (w[0].parse::<u64>().ok(), w.get(5), w.get(6).and_then(|s| s.parse::<u64>().ok())) else { continue };
        if f <= last {
            runs.entry(ty).or_default().0 += 1;
            ids.entry((ty, id)).or_default().0 += 1;
        }
    }
    for (ty, v) in &ours.0 {
        runs.entry(ty).or_default().1 = v.len();
        for r in v {
            ids.entry((ty, r.1)).or_default().1 += 1;
        }
    }
    let diff: Vec<String> = runs.iter().filter(|r| r.1.0 != r.1.1).map(|(t, (v, o))| format!("{t}:{v}/{o}")).collect();
    println!("NetworkPositionTick runs to f{last} differing (type: vanilla/ours): {}", diff.join(" "));
    let diff: Vec<String> = ids.iter().filter(|r| GEN1.contains(&r.0.0) && r.1.0 != r.1.1).map(|((t, id), (v, o))| format!("{t} {id}:{v}/{o}")).collect();
    println!("NetworkPositionTick Gen1 runs differing (id: vanilla/ours): {}", diff.join(" "));
    for ty in GEN1 {
        let ticks = ours.0.get(ty).map_or(&[][..], Vec::as_slice);
        let ids: std::collections::HashSet<u64> = ticks.iter().map(|r| r.1).collect();
        score(&text, ty, ty, ticks, |id| ids.contains(&id));
    }
}

/// Prints `ty`'s score at frame offsets -1..=1, per NPC and the first strays; returns offset 0's.
fn score(text: &str, ty: &str, label: &str, ours: &[Row], paired: impl Fn(u64) -> bool) -> Score {
    let want: HashMap<Key, [f32; 3]> = rows(text, "BaseEntity.NetworkPositionTick", ty).into_iter().map(|(f, id, p)| ((f, id), p)).collect();
    let ours: HashMap<Key, [f32; 3]> = ours.iter().map(|&(f, id, p)| ((f, id), p)).collect();
    for k in [-1, 1] {
        println!("{label} poses at offset {k}: {:?}", tally(&want, &ours, k).0);
    }
    let (s, first) = tally(&want, &ours, 0);
    let mut per: BTreeMap<u64, (usize, usize, usize)> = BTreeMap::new();
    for (k, v) in &want {
        let e = per.entry(k.1).or_default();
        e.0 += 1;
        e.1 += usize::from(ours.get(k).is_some_and(|o| d2(*o, *v) <= 1e-4));
        e.2 += usize::from(ours.get(k).is_some_and(|o| o.map(f32::to_bits) == v.map(f32::to_bits)));
    }
    let shown: Vec<String> = per.iter().filter(|p| paired(*p.0)).map(|(id, (n, ok, ex))| format!("{id}:{ex}/{ok}/{n}")).collect();
    println!("{label} paired (id: exact / within 1 cm / rows): {}", shown.join(" "));
    let mut by_frame: Vec<(u64, u64)> = first.into_iter().map(|(id, f)| (f, id)).collect();
    by_frame.sort_unstable();
    println!("{label} first strays (frame, id): {:?}", &by_frame[..by_frame.len().min(8)]);
    // RSF_SCI2_ID / RSF_NPC_ID=<vanilla id>[,<id>…] picks the NPCs to print (else the first stray)
    let var = if ty == "ScientistNPC2" { "RSF_SCI2_ID" } else { "RSF_NPC_ID" };
    let picks: Vec<u64> = std::env::var(var).unwrap_or_default().split(',').filter_map(|s| s.parse().ok()).filter(|id| per.contains_key(id)).collect();
    let first_seen = |id: u64| want.keys().filter(|k| k.1 == id).map(|k| k.0).min().map(|f| (f, id));
    let stray_or_first = |id: u64| by_frame.iter().copied().find(|b| b.1 == id).or_else(|| first_seen(id));
    let chosen: Vec<(u64, u64)> = if picks.is_empty() { by_frame.first().copied().into_iter().collect() } else { picks.into_iter().filter_map(stray_or_first).collect() };
    for (f0, id) in chosen {
        let first_ours = ours.keys().filter(|k| k.1 == id).map(|k| k.0).min();
        let inexact = want.iter().filter(|(k, v)| k.1 == id && ours.get(k).is_some_and(|o| o.map(f32::to_bits) != v.map(f32::to_bits))).map(|(k, _)| k.0).min();
        println!("{label} {id}: ours from f{first_ours:?}, first inexact f{inexact:?}");
        let around = inexact.filter(|&i| i + 4 < f0).map(|i| i.saturating_sub(2)..i + 3).into_iter().flatten();
        for f in around.chain(f0.saturating_sub(4)..f0 + 4) {
            println!("  f{f} vanilla {:?} ours {:?}", want.get(&(f, id)), ours.get(&(f, id)));
        }
    }
    println!("{label} poses over {} NPCs: {s:?}", per.len());
    s
}

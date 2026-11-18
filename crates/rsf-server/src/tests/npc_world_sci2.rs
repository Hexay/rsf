//! The world check's scientist2 score: ours' pose after each scientist's tick against vanilla's
//! `BaseEntity.NetworkPositionTick ScientistNPC2` rows in det-invokes.txt (`@x,y,z` hex bits),
//! paired by (det frame, net id). Ids pair by spawn pose: vanilla's spawn-frame
//! `SendGlobalNetworkUpdate` row against ours' attach pose (the save's later ids can be offset).

use std::collections::{BTreeMap, HashMap};

use crate::npc::sci2::Sci2Poses;

type Key = (u64, u64);

/// `method`'s ScientistNPC2 rows: (frame, id, position).
fn rows(text: &str, method: &str) -> Vec<(u64, u64, [f32; 3])> {
    let pat = format!(" {method} ScientistNPC2 ");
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
fn pair_ids(want: &[(u64, u64, [f32; 3])], ours: &[(u64, [f32; 3])]) -> HashMap<u64, u64> {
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

/// The tally at frame offset `k` (ours' frame = vanilla's + k), and each scientist's first frame
/// more than 1 cm off.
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

/// Prints the score at frame offsets -1..=1 and the first strays; returns offset 0's.
pub fn report(dir: &std::path::Path, ours: &Sci2Poses) -> Score {
    let text = std::fs::read_to_string(dir.join("det-invokes.txt")).unwrap_or_default();
    let want: HashMap<Key, [f32; 3]> = rows(&text, "BaseEntity.NetworkPositionTick").into_iter().map(|(f, id, p)| ((f, id), p)).collect();
    let ids = pair_ids(&rows(&text, "BaseNetworkable.SendGlobalNetworkUpdate"), &ours.spawns);
    println!("scientist2: {} of ours' {} paired by spawn pose", ids.len(), ours.spawns.len());
    let ours: HashMap<Key, [f32; 3]> = ours.ticks.iter().filter_map(|&(f, id, p)| Some(((f, *ids.get(&id)?), p))).collect();
    for k in [-1, 1] {
        println!("scientist2 poses at offset {k}: {:?}", tally(&want, &ours, k).0);
    }
    let (s, first) = tally(&want, &ours, 0);
    let mut per: BTreeMap<u64, (usize, usize, usize)> = BTreeMap::new();
    for (k, v) in &want {
        let e = per.entry(k.1).or_default();
        e.0 += 1;
        e.1 += usize::from(ours.get(k).is_some_and(|o| d2(*o, *v) <= 1e-4));
        e.2 += usize::from(ours.get(k).is_some_and(|o| o.map(f32::to_bits) == v.map(f32::to_bits)));
    }
    let paired: Vec<String> = per.iter().filter(|p| ids.values().any(|v| v == p.0)).map(|(id, (n, ok, ex))| format!("{id}:{ex}/{ok}/{n}")).collect();
    println!("scientist2 paired (id: exact / within 1 cm / rows): {}", paired.join(" "));
    let mut by_frame: Vec<(u64, u64)> = first.into_iter().map(|(id, f)| (f, id)).collect();
    by_frame.sort_unstable();
    println!("scientist2 first strays (frame, id): {:?}", &by_frame[..by_frame.len().min(8)]);
    // RSF_SCI2_ID=<vanilla id> picks the scientist to print
    let pick = std::env::var("RSF_SCI2_ID").ok().and_then(|s| s.parse::<u64>().ok());
    let first_seen = |id: u64| want.keys().filter(|k| k.1 == id).map(|k| k.0).min().map(|f| (f, id));
    let chosen = by_frame.iter().copied().find(|b| pick.is_none_or(|id| b.1 == id)).or_else(|| pick.and_then(first_seen));
    if let Some((f0, id)) = chosen {
        let first_ours = ours.keys().filter(|k| k.1 == id).map(|k| k.0).min();
        println!("scientist2 {id}: ours from f{first_ours:?}");
        for f in f0.saturating_sub(4)..f0 + 4 {
            println!("  f{f} vanilla {:?} ours {:?}", want.get(&(f, id)), ours.get(&(f, id)));
        }
    }
    println!("scientist2 poses over {} scientists: {s:?}", want.keys().map(|k| k.1).collect::<std::collections::HashSet<_>>().len());
    s
}

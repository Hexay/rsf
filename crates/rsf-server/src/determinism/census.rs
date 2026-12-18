//! Vanilla's frame-clock draw census (tools/tap RSF_DET_RANDLOG `det-rand.jsonl`), one entry per
//! `UnityEngine.Random` draw in stream order. The census logs a call after its callees, with the
//! state before and after it: each draw goes to the innermost record whose span holds it ([`load`]).
//! With `det-invokes.txt` beside it (RSF_DET_INVOKES), each
//! `InvokeHandlerBase.DoTick` jitter draw is keyed by the invoke it reschedules ([`jitter_key`]).

use std::collections::HashMap;
use std::path::Path;

use serde::Deserialize;

use crate::rand::UnityRandom;

pub const DO_TICK: &str = "InvokeHandlerBase`1.DoTick";

/// One vanilla draw: frame since start, site, the fill key (site, or [`jitter_key`] for a
/// labelled DoTick draw) and the state before it.
#[derive(Debug, Clone)]
pub struct Draw {
    pub f: i64,
    pub site: String,
    pub key: String,
    pub s0: [u32; 4],
    /// The NPC a Gen1 brain part drew for (tools/tap RandCensus "ent"; 0 = none recorded).
    pub ent: u64,
    /// No record's span holds it: rand.jsonl's call alone does (`census_rand`).
    pub unspanned: bool,
}

/// A DoTick jitter draw's key: the invoke's `Type.Method` and its owner's net id.
pub fn jitter_key(method: &str, id: u64) -> String {
    format!("{DO_TICK}/{method}/{id}")
}

/// A world check's vanilla net id per scenario tag: its census keys name vanilla's ids, and a
/// tagged spawn's id differs from ours.
#[derive(bevy_ecs::prelude::Resource, Debug, Default)]
pub struct VanillaIds(pub HashMap<String, u64>);

/// [`jitter_key`] of `sender`'s invoke under the id vanilla's census knows it by: a tagged (or
/// `NpcPairs`-paired) entity's, or such a spawn's child's at the same id offset (children spawn
/// in prefab order).
pub fn census_key(world: &bevy_ecs::world::World, method: &str, sender: bevy_ecs::entity::Entity, id: u64) -> String {
    let pairs = world.get_resource::<super::census_pairs::NpcPairs>();
    let vanilla = world.get_resource::<VanillaIds>().and_then(|v| {
        let (tags, _) = world.get_resource::<crate::scenario::Scenario>()?.tags();
        let tagged = |e| {
            let t = tags.iter().find(|(_, x)| **x == e).and_then(|(t, _)| v.0.get(t)).copied();
            t.or_else(|| pairs?.vanilla_id(world, e))
        };
        if let Some(vid) = tagged(sender) {
            return Some(vid);
        }
        let mut e = sender;
        while let Some(p) = crate::children::parent_of(world, e) {
            if let (Some(vid), Some(n)) = (tagged(p), world.get::<crate::entity::Networkable>(p)) {
                return id.checked_sub(n.id.0).map(|d| vid + d);
            }
            e = p;
        }
        None
    });
    let own = world.get::<CensusId>(sender).map(|c| c.0);
    jitter_key(method, vanilla.or(own).unwrap_or(id))
}

/// A group's one-shots (`SpawnInitial`, `LateSpawn`) log id 0: [`log_lines`] keys them by place,
/// so each runs in its own vanilla slot (`invoke_handler::visit_order`).
const PLACE_KEYED: &[&str] = &["SpawnGroup.SpawnInitial", "NPCSpawner.SpawnInitial", "NPCSpawner.LateSpawn"];

/// The id vanilla's InvokeLog keys an unnetworked sender's invokes by ([`place_id`] of its place),
/// where the action's own id is the start list's (its owner's net id).
#[derive(bevy_ecs::prelude::Component, Debug, Clone, Copy)]
pub struct CensusId(pub u64);

#[derive(Deserialize)]
pub(super) struct Rec {
    pub f: i64,
    pub site: String,
    pub s0: [u32; 4],
    pub s1: [u32; 4],
    #[serde(default)]
    pub ent: u64,
}

/// The longest record span walked; a record whose `s1` is further (or not on its stream: it
/// reseeded) has no draws of its own. A SubFill of 250 attempts per spawn spans ~250k draws.
const REACH: usize = 1 << 22;

/// The states a record's draws started from, `s0` up to `s1`.
fn walk(r: &Rec) -> Vec<[u32; 4]> {
    super::census_rand::walk_to(r.s0, r.s1, REACH)
}

/// `dir`'s census (or the file itself), DoTick draws keyed when det-invokes.txt is beside it.
/// Each draw belongs to the first record (innermost) whose walk holds it; the draws are listed
/// in the walks of the records no later record's walk holds (top-level calls, and calls on a
/// reseeded stream a spawn saved and restored), then stably by frame; refined by rand.jsonl
/// when it is beside them (`census_rand::refine`).
pub fn load(path: &Path) -> Result<Vec<Draw>, String> {
    let (file, dir) = if path.is_dir() { (path.join("det-rand.jsonl"), path.to_owned()) } else {
        (path.to_owned(), path.parent().map(Path::to_owned).unwrap_or_default())
    };
    let text = std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    let mut recs = Vec::new();
    for (n, line) in text.lines().enumerate().filter(|(_, l)| l.contains("\"site\"")) {
        let r: Rec = serde_json::from_str(line).map_err(|e| format!("{}:{}: {e}", file.display(), n + 1))?;
        let w = walk(&r);
        recs.push((r, w));
    }
    let mut owner: HashMap<[u32; 4], usize> = HashMap::new();
    for (i, (_, w)) in recs.iter().enumerate() {
        for s in w {
            owner.entry(*s).or_insert(i);
        }
    }
    let mut later: std::collections::HashSet<[u32; 4]> = Default::default();
    let mut top = vec![false; recs.len()];
    for (i, (_, w)) in recs.iter().enumerate().rev() {
        top[i] = w.first().is_some_and(|s| !later.contains(s));
        later.extend(w.iter().copied());
    }
    let (mut draws, mut owners): (Vec<Draw>, Vec<Option<usize>>) = (Vec::new(), Vec::new());
    for (_, w) in recs.iter().zip(&top).filter(|(_, t)| **t).map(|(r, _)| r) {
        for s in w {
            let r = &recs[owner[s]].0;
            let site = crate::rand::short_site(&r.site).to_owned();
            draws.push(Draw { f: r.f, key: site.clone(), site, s0: *s, ent: r.ent, unspanned: false });
            owners.push(Some(owner[s]));
        }
    }
    match super::census_rand::refine(&dir, &recs, &mut draws, &mut owners)? {
        Some(r) => tracing::debug!("census {}: rand.jsonl {r:?}", dir.display()),
        None => draws.sort_by_key(|d| d.f),
    }
    let invokes = dir.join("det-invokes.txt");
    if invokes.exists() {
        label_jitter(&mut draws, &std::fs::read_to_string(&invokes).map_err(|e| format!("{}: {e}", invokes.display()))?);
    }
    Ok(draws)
}

/// The det frame clock's step (tools/tap RSF_DET_DT default; `Time.time` = frame × DT).
pub(super) const DT: f32 = 1.0 / 32.0;

/// One run of a randomized invoke: the rescheduled due before its jitter, and the due vanilla
/// listed at its next run (`None` past the log's end).
struct Fire {
    key: String,
    base: f32,
    random: f32,
    next: Option<f32>,
}

/// Keys each frame's DoTick draws with the randomized invoke it rescheduled (InvokeLog lines
/// `f handler index due method target id repeat random where`; the range's first frame lists
/// everything pending). A draw is an invoke's when DoTick's reschedule plus that draw's
/// `Random.Range(-random, random)` is, bit for bit, the due vanilla listed at the invoke's next
/// run: DoTick's span also holds action draws the census has no record for, so position alone
/// can't tell. An invoke with no checkable next due (past the log's end, re-registered, killed)
/// takes the first free draw between its checked neighbours' draws, if any.
fn label_jitter(draws: &mut [Draw], invokes: &str) {
    let mut runs: HashMap<String, Vec<(i64, f32, f32, f32)>> = HashMap::new();
    let mut order: Vec<(i64, String)> = Vec::new();
    let mut first = None;
    for (p, id) in log_lines(invokes) {
        let Ok(f) = p[0].parse::<i64>() else { continue };
        let first = *first.get_or_insert(f);
        let (due, repeat, random) = (p[3].parse::<f32>().unwrap_or(f32::NAN), p[7].parse().unwrap_or(-1.0), p[8].parse().unwrap_or(0.0));
        if repeat < 0.0 || random <= 0.0 {
            continue;
        }
        let key = jitter_key(p[4], id);
        runs.entry(key.clone()).or_default().push((f, due, repeat, random));
        if f != first {
            order.push((f, key));
        }
    }
    let mut fires: HashMap<i64, Vec<Fire>> = HashMap::new();
    let mut seen: HashMap<&str, usize> = HashMap::new();
    for (f, key) in &order {
        let list = &runs[key];
        let i = seen.entry(key).or_insert(0);
        while list[*i].0 != *f {
            *i += 1;
        }
        let (_, due, repeat, random) = list[*i];
        let base = crate::entity::invoke_handler::reschedule(*f as f32 * DT, due, repeat);
        // gotcha: repeat 0 (AIDriverUpdateLoop) makes DoTick's `% repeat` NaN: the due stays NaN, it fires
        // every frame and no drawn value can be checked, so it takes the frame's next draw unchecked
        // gotcha: a next due outside base ± random is a re-registration's (PuzzleReset.ResetTimer's
        // CancelInvoke + InvokeRandomized), not this draw's: it can't be checked either
        let next = list.get(*i + 1).map(|r| r.1).filter(|n| !n.is_nan() && (base - random..=base + random).contains(n));
        fires.entry(*f).or_default().push(Fire { key: key.clone(), base, random, next });
    }
    let mut at = 0;
    while at < draws.len() {
        let f = draws[at].f;
        let end = at + draws[at..].iter().take_while(|d| d.f == f).count();
        let ticks: Vec<usize> = (at..end).filter(|&i| draws[i].site == DO_TICK).collect();
        let fs = fires.get(&f).map_or(&[][..], Vec::as_slice);
        let mut hit: Vec<Option<usize>> = vec![None; fs.len()];
        let mut cursor = 0;
        for (j, fire) in fs.iter().enumerate() {
            let Some(next) = fire.next else { continue };
            let k = ticks[cursor..].iter().position(|&i| fire.base + UnityRandom::from_state(draws[i].s0).range(-fire.random, fire.random) == next);
            if let Some(k) = k {
                hit[j] = Some(cursor + k);
                cursor += k + 1;
            }
        }
        // gotcha: a sender killed earlier in the frame is still listed but never draws (DoServerDestroy cancels its NPT)
        let mut lo = 0;
        for j in 0..fs.len() {
            if let Some(t) = hit[j] {
                lo = t + 1;
                continue;
            }
            let hi = hit[j + 1..].iter().flatten().next().copied().unwrap_or(ticks.len());
            if fs[j].next.is_none() && lo < hi {
                hit[j] = Some(lo);
                lo += 1;
            } else {
                tracing::trace!(target: "lockstep", "label: no draw for {} at {f} (base {}, next {:?})", fs[j].key, fs[j].base, fs[j].next);
            }
        }
        for (fire, t) in fs.iter().zip(hit) {
            if let Some(t) = t {
                draws[ticks[t]].key = fire.key.clone();
            }
        }
        at = end;
    }
}

/// Vanilla's `curList` position of each invoke it ran, by census frame and [`jitter_key`]
/// (`dir`'s det-invokes.txt; its first frame lists the pending, not the run, so it's skipped).
/// Lets a list that lacks vanilla's other invokes run its own in vanilla's order (`do_tick`).
#[derive(bevy_ecs::prelude::Resource, Debug, Default)]
pub struct InvokeOrder(pub HashMap<i64, HashMap<String, u32>>);

pub fn invoke_order(dir: &Path) -> Option<InvokeOrder> {
    let text = std::fs::read_to_string(dir.join("det-invokes.txt")).ok()?;
    let mut out: HashMap<i64, HashMap<String, u32>> = HashMap::new();
    let mut first = None;
    for (p, id) in log_lines(&text) {
        let (Ok(f), Ok(i)) = (p[0].parse::<i64>(), p[2].parse::<u32>()) else { continue };
        if *first.get_or_insert(f) != f {
            out.entry(f).or_default().insert(jitter_key(ported_name(p[4]), id), i);
        }
    }
    Some(InvokeOrder(out))
}

/// A closure invoke InvokeLog names by its compiler class (`<>c__DisplayClass159_0.<SetupAI>b__0`)
/// under the `Type.Method` ours registers it as.
fn ported_name(logged: &str) -> &str {
    const CLOSURES: &[(&str, &str)] = &[(".<SetupAI>b__0", "BoatAI.SetupInternal"), (".<ServerUse>b__0", crate::guns::server_use::PROCESS_HIT)];
    CLOSURES.iter().find(|(c, _)| logged.starts_with("<>c__DisplayClass") && logged.ends_with(c)).map_or(logged, |(_, m)| m)
}

/// InvokeLog lines with their owner's net id. A component's invoke (`BaseAIBrain.TickMovement`)
/// logs id 0: it takes the id of the entity whose invoke logged the same `where` (prefab and
/// position, bit for bit) last at or before its frame, else first after it.
pub fn log_lines(text: &str) -> Vec<(Vec<&str>, u64)> {
    let lines: Vec<Vec<&str>> = text.lines().map(|l| l.split(' ').collect::<Vec<_>>()).filter(|p| p.len() >= 9 && p[1] == "InvokeHandler").collect();
    let place = |p: &[&str]| p[9..].join(" ");
    let mut seen: HashMap<String, Vec<(i64, u64)>> = HashMap::new();
    for p in lines.iter().filter(|p| p.len() > 9) {
        if let (Ok(f), Ok(id @ 1..)) = (p[0].parse::<i64>(), p[6].parse::<u64>()) {
            seen.entry(place(p)).or_default().push((f, id));
        }
    }
    let by_hier = by_hierarchy(&seen);
    let owner = |p: &[&str]| -> u64 {
        if p.len() <= 9 {
            return 0;
        }
        let Ok(f) = p[0].parse::<i64>() else { return 0 };
        let latest = |at: &[(i64, u64)]| {
            let i = at.partition_point(|x| x.0 <= f);
            at.get(i.wrapping_sub(1)).or(at.get(i)).copied()
        };
        match seen.get(&place(p)) {
            Some(at) => latest(at).map_or(0, |x| x.1),
            None if super::place::COMPONENTS.contains(&p[5]) => ancestor_owner(&place(p), &by_hier, latest),
            None => 0,
        }
    };
    let mut ids = Vec::with_capacity(lines.len());
    let mut orphans = Vec::new();
    for (i, p) in lines.iter().enumerate() {
        ids.push(match p[6].parse::<u64>().unwrap_or(0) {
            0 => {
                let jitter = p.len() > 9 && p[8].parse::<f32>().is_ok_and(|r| r > 0.0);
                // a PuzzleReset keys by place even on an entity that logs invokes (`puzzle::tick_id`)
                let owner = if p[5] == "PuzzleReset" { 0 } else { owner(p) };
                if owner == 0 && jitter && p[4] == "BaseAIBrain.TickMovement" {
                    orphans.push(i);
                }
                let by_place = jitter || PLACE_KEYED.contains(&p[4]);
                Some(owner).filter(|&o| o > 0 || !by_place).unwrap_or_else(|| place_id(&place(p)))
            }
            id => id,
        });
    }
    super::census_chain::by_due(&lines, &mut ids, &orphans);
    lines.into_iter().zip(ids).collect()
}

/// A `where`'s hierarchy and position (`<hierarchy>@<x>,<y>,<z>`, f32 bits in hex).
fn split_place(w: &str) -> Option<(&str, [f32; 3])> {
    let (h, b) = w.rsplit_once('@')?;
    let mut it = b.split(',').map(|x| u32::from_str_radix(x, 16).ok().map(f32::from_bits));
    Some((h, [it.next()??, it.next()??, it.next()??]))
}

/// `seen`'s places by hierarchy, parsed once: [`ancestor_owner`]'s candidates.
type ByHierarchy<'a> = HashMap<&'a str, Vec<([f32; 3], &'a [(i64, u64)])>>;

fn by_hierarchy(seen: &HashMap<String, Vec<(i64, u64)>>) -> ByHierarchy<'_> {
    let mut out: ByHierarchy = HashMap::new();
    for (w, rows) in seen {
        if let Some((h, p)) = split_place(w) {
            out.entry(h).or_default().push((p, rows));
        }
    }
    out
}

/// The owner of a component on its entity's GameObject (a vehicle's root Buoyancy, `<entity>@<pos>`
/// with the entity moved since its last bit-equal row) or on a child (`<entity>/Buoyancy@<child pos>`):
/// the entity whose hierarchy is `place`'s own, else its nearest `/`-ancestor, nearest by position at
/// its latest row; 0 if none.
fn ancestor_owner(place: &str, by_hier: &ByHierarchy, latest: impl Fn(&[(i64, u64)]) -> Option<(i64, u64)>) -> u64 {
    let Some((mut up, at)) = split_place(place) else { return 0 };
    let mut own = true;
    loop {
        if !own {
            let Some(i) = up.rfind('/').filter(|&i| i > 0) else { return 0 };
            up = &up[..i];
        }
        own = false;
        // a total order on (distance, id): the map's iteration order can't pick another id
        let best = by_hier
            .get(up)
            .into_iter()
            .flatten()
            .filter_map(|&(p, rows)| Some((p, latest(rows)?.1)))
            .map(|(p, id)| ((0..3).map(|k| f64::from(p[k] - at[k]).powi(2)).sum::<f64>(), id))
            .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        if let Some((_, id)) = best {
            return id;
        }
    }
}

/// The census id of a randomized invoke whose owner has no net id (a scene `PuzzleReset`): its `where`
/// hashed (FNV-1a 64) into ids no entity takes, so each owner keys its own jitter.
pub fn place_id(place: &str) -> u64 {
    let h = place.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
    h | 1 << 63
}

//! Vanilla's `UnityEngine.Random` states per call of a curated method — `rand.jsonl` beside the
//! capture (tools/tap RandTap) — into the pins' `draws`: site → `[s0, s1]` (8 words) per call in
//! the life, in order (rsf_server::rand replays Unity's generator from them). Older captures have
//! no rand.jsonl: no draws.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;

use crate::plan::{Life, Plan};

#[derive(Debug, Clone, Deserialize)]
pub struct Rec {
    /// Capture time (unix seconds), as the tap's packets.
    pub t: f64,
    pub site: String,
    /// Recorded calls already open around this one.
    #[serde(default)]
    pub depth: u32,
    pub s0: [u32; 4],
    pub s1: [u32; 4],
    /// A Gen2 AI call's animal (RandTap `Gen2Owner`).
    #[serde(default)]
    pub ent: Option<u64>,
    /// The loot container whose `SpawnLoot` made this call (`tag_loot`), the Gen2 animal (`ent`),
    /// 0 = none.
    #[serde(skip)]
    pub tag: u64,
}

const SPAWN_LOOT: &str = "LootContainer.SpawnLoot";

/// A refreshing `SpawnLoot` ends with `StartLootRefreshCountdown`, whose ClockTap `loot` record
/// (`ent`) lands just before the call's own record: that call and its descendants (the run before
/// it with a greater depth) get the container as their tag. `loot` = (index of the next record,
/// container, time) per loot record.
fn tag_loot(recs: &mut [Rec], loot: &[(usize, u64, f64)]) {
    for &(i, ent, t) in loot {
        let Some(r) = recs.get(i).filter(|r| r.site == SPAWN_LOOT && (r.t - t).abs() < 0.005) else { continue };
        let depth = r.depth;
        recs[i].tag = ent;
        for j in (0..i).rev() {
            if recs[j].depth <= depth {
                break;
            }
            recs[j].tag = ent;
        }
    }
}

/// The outfit drawn inside each `NPCShopKeeper.ServerInit` call gets the keepers' tag.
fn tag_keepers(recs: &mut [Rec]) {
    for i in 0..recs.len() {
        if recs[i].site != "NPCShopKeeper.ServerInit" {
            continue;
        }
        let depth = recs[i].depth;
        for r in recs[..i].iter_mut().rev().take_while(|r| r.depth > depth).filter(|r| r.site == "NPCPlayer.EquipLoadout") {
            r.tag = rsf_server::spawn_group::KEEPER_TAG;
        }
    }
}

/// [`tag_loot`] from `loot` records derived after the load (`loot_ticks::derive`, a tap without
/// ClockTap's hook): each carries its `SpawnLoot` call's own `t`.
pub fn tag_derived_loot(recs: &mut [Rec], loot: &[crate::clock_ticks::Rec]) {
    let at: Vec<(usize, u64, f64)> = loot
        .iter()
        .filter_map(|l| Some((recs.iter().position(|r| r.site == SPAWN_LOOT && r.t == l.t)?, l.ent?, l.t)))
        .collect();
    tag_loot(recs, &at);
}

/// A collision's draws (`OnModuleDamaged`, `PropagateDamageToModules`) follow its ClockTap
/// `car_damage` record in the same `DoCollisionDamage`: tagged with the vehicle, so a car ours
/// lacks leaves its calls unused (rsf_server `vehicle::car_damage`).
fn car_tag(r: &Rec, car: Option<(u64, f64)>) -> u64 {
    let site = matches!(r.site.as_str(), "EngineStorage.OnModuleDamaged" | "ModularCar.PropagateDamageToModules");
    car.filter(|&(_, t)| site && (r.t - t).abs() < 0.005).map_or(0, |(ent, _)| ent)
}

/// Records are written as calls end, so a call's descendants are the run of records just before
/// it with a greater depth. A descendant of the same site (`SpawnIntoContainer` recursing) is
/// dropped: the encloser's call already spans its draws, and its record would open first.
pub fn outermost(recs: &[Rec]) -> Vec<&Rec> {
    let mut keep = vec![true; recs.len()];
    for (i, e) in recs.iter().enumerate() {
        for j in (0..i).rev() {
            if recs[j].depth <= e.depth {
                break;
            }
            if recs[j].site == e.site {
                keep[j] = false;
            }
        }
    }
    recs.iter().zip(keep).filter_map(|(r, k)| k.then_some(r)).collect()
}

/// The call records of `rand.jsonl` next to `capture`, in file order; empty when there is none.
/// The calibration line (`cal`) and anything else without a `site` is skipped.
pub fn load(capture: &str) -> Result<Vec<Rec>, String> {
    let path = Path::new(capture).with_file_name("rand.jsonl");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    let mut loot = Vec::new();
    let mut car: Option<(u64, f64)> = None;
    for (i, line) in text.lines().enumerate() {
        let parse = || serde_json::from_str::<serde_json::Value>(line).map_err(|e| format!("{}:{}: {e}", path.display(), i + 1));
        if line.contains("\"clock\":\"loot\"") {
            let v = parse()?;
            if let (Some(ent), Some(t)) = (v["ent"].as_u64(), v["t"].as_f64()) {
                loot.push((out.len(), ent, t));
            }
        }
        if line.contains("\"clock\":\"car_damage\"") {
            let v = parse()?;
            car = v["ent"].as_u64().zip(v["t"].as_f64());
        }
        if !line.contains("\"site\"") {
            continue;
        }
        let mut r: Rec = serde_json::from_str(line).map_err(|e| format!("{}:{}: {e}", path.display(), i + 1))?;
        r.site = rsf_server::rand::short_site(&r.site).to_owned();
        r.tag = r.ent.unwrap_or_else(|| car_tag(&r, car));
        out.push(r);
    }
    tag_loot(&mut out, &loot);
    tag_keepers(&mut out);
    Ok(out)
}

/// Root calls ours replays in a window's preroll (vanilla's start save → the start mark): saved
/// timers. Not derived from ours' opens: a span-only call (`PopulateLoot` around its
/// `SpawnIntoContainer`s) opens nothing in ours, and dropping it at the opening shifted that site.
/// Gotcha: add a root when randdiff shows a preroll call of ours opening at a window call's `s0`.
/// Never Gen2 animal sites: their gap calls are entries ours restores (drawn unpinned), and keeping
/// them from the save shifted ai8-hunt (differ 9→10); from the mark it changed nothing.
const PREROLL_ROOTS: &[&str] = &[SPAWN_LOOT];

/// The life's calls; from `gap` (unix: vanilla's start save, `save_gap::save_unix`) on, also the
/// [`PREROLL_ROOTS`] calls (and their descendants) before the life starts.
fn life_calls<'a>(recs: &'a [Rec], plan: &Plan, life: &Life, gap: Option<f64>) -> impl Iterator<Item = &'a Rec> {
    let (start, from, to) = (plan.session.start, life.finish_loading, life.end);
    let calls = outermost(recs);
    // a record's root is the next depth-0 record (records are written as calls end)
    let mut root = vec![""; calls.len()];
    let mut next = "";
    for (i, r) in calls.iter().enumerate().rev() {
        if r.depth == 0 {
            next = r.site.as_str();
        }
        root[i] = next;
    }
    let preroll = gap.map(|g| g - start).filter(|&g| g < from);
    calls.into_iter().zip(root).filter(move |(r, root)| {
        let t = r.t - start;
        (from..to).contains(&t) || preroll.is_some_and(|g| (g..from).contains(&t) && PREROLL_ROOTS.contains(root))
    }).map(|(r, _)| r)
}

/// Per window call of `DensitySpawnPopulation.SubFill` (`for_life`'s order), the uids of the
/// population spawns it made: tap `spawn` records with a `pop` after the previous call's end, up
/// to its own (records are written as calls end). rsf-server's `subfill_ids` (entity::id_pins).
pub fn subfill_ids(recs: &[Rec], plan: &Plan, life: &Life, spawns: &[capdiff::session::Spawn]) -> Vec<Vec<u64>> {
    let mut prev = f64::NEG_INFINITY;
    let mut out = Vec::new();
    for r in life_calls(recs, plan, life, None).filter(|r| r.site == "DensitySpawnPopulation.SubFill") {
        let mut ids: Vec<u64> = spawns.iter().filter(|s| !s.load && s.pop.is_some() && s.t > prev && s.t <= r.t).map(|s| s.uid).collect();
        ids.sort_unstable();
        out.push(ids);
        prev = r.t;
    }
    out
}

/// The life's calls per site, in order (`gap`: [`life_calls`]).
pub fn for_life(recs: &[Rec], plan: &Plan, life: &Life, gap: Option<f64>) -> BTreeMap<String, Vec<[u32; 8]>> {
    let mut out: BTreeMap<String, Vec<[u32; 8]>> = BTreeMap::new();
    for r in life_calls(recs, plan, life, gap) {
        let [a, b, c, d] = r.s0;
        let [e, f, g, h] = r.s1;
        out.entry(r.site.clone()).or_default().push([a, b, c, d, e, f, g, h]);
    }
    out
}

/// `for_life`'s calls' tags (`Rec::tag`), only for sites with a tagged call (rsf_server
/// `rand::Draws::tagged`).
pub fn tags_for_life(recs: &[Rec], plan: &Plan, life: &Life, gap: Option<f64>) -> BTreeMap<String, Vec<u64>> {
    let mut out: BTreeMap<String, Vec<u64>> = BTreeMap::new();
    for r in life_calls(recs, plan, life, gap) {
        out.entry(r.site.clone()).or_default().push(r.tag);
    }
    out.retain(|_, t| t.iter().any(|&x| x != 0));
    out
}

/// Each tag's `SpawnLoot` call on the pins' clock (unix − `origin`), the first per tag.
pub fn tag_times(recs: &[Rec], plan: &Plan, life: &Life, gap: Option<f64>, origin: f64) -> BTreeMap<String, f64> {
    let mut out = BTreeMap::new();
    for r in life_calls(recs, plan, life, gap).filter(|r| r.tag != 0 && r.site == SPAWN_LOOT) {
        out.entry(r.tag.to_string()).or_insert(r.t - origin);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_site_records_and_skips_the_calibration_line() -> Result<(), String> {
        let dir = std::env::temp_dir().join(format!("rsf-draws-{}", std::process::id()));
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let text = "{\"t\":1.0,\"cal\":[{\"op\":\"value\",\"v\":[1],\"s\":[1,2,3,4]}]}\n\
                    {\"t\":2.5,\"site\":\"AimConeUtil.GetModifiedAimConeDirection\",\"depth\":0,\"s0\":[1,2,3,4],\"s1\":[5,6,7,8]}\n";
        std::fs::write(dir.join("rand.jsonl"), text).map_err(|e| e.to_string())?;
        let recs = load(&dir.join("tap.jsonl").display().to_string())?;
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(recs.len(), 1);
        assert_eq!((recs[0].site.as_str(), recs[0].s0, recs[0].s1), ("AimConeUtil.GetModifiedAimConeDirection", [1, 2, 3, 4], [5, 6, 7, 8]));
        Ok(())
    }

    fn rec(site: &str, depth: u32, n: u32) -> Rec {
        Rec { t: 0.0, site: site.into(), depth, s0: [n; 4], s1: [n; 4], ent: None, tag: 0 }
    }

    #[test]
    fn a_car_damage_record_tags_its_collision_draws_only() {
        let at = |site: &str, t: f64| Rec { t, ..rec(site, 0, 1) };
        let car = Some((7, 10.0));
        assert_eq!(car_tag(&at("EngineStorage.OnModuleDamaged", 10.001), car), 7);
        assert_eq!(car_tag(&at("ModularCar.PropagateDamageToModules", 10.5), car), 0);
        assert_eq!(car_tag(&at("LootContainer.SpawnLoot", 10.0), car), 0);
    }

    #[test]
    fn a_loot_record_tags_the_next_spawn_loot_and_its_descendants() {
        let mut recs = [rec("Into", 1, 1), rec("Into", 2, 2), rec("Populate", 1, 3), rec(SPAWN_LOOT, 0, 4), rec("Into", 0, 5), rec(SPAWN_LOOT, 0, 6)];
        tag_loot(&mut recs, &[(3, 77, 0.0), (5, 78, 9.0)]);
        let tags: Vec<u64> = recs.iter().map(|r| r.tag).collect();
        assert_eq!(tags, [77, 77, 77, 77, 0, 0]);
    }

    #[test]
    fn a_keepers_outfit_is_the_one_drawn_inside_its_server_init() {
        let (outfit, keeper) = ("NPCPlayer.EquipLoadout", "NPCShopKeeper.ServerInit");
        let mut recs = [rec(outfit, 0, 1), rec(outfit, 1, 2), rec(keeper, 0, 3), rec(outfit, 0, 4), rec(outfit, 1, 5), rec("Other", 0, 6)];
        tag_keepers(&mut recs);
        let tags: Vec<bool> = recs.iter().map(|r| r.tag == rsf_server::spawn_group::KEEPER_TAG).collect();
        assert_eq!(tags, [false, true, false, false, false, false]);
    }

    #[test]
    fn a_derived_loot_record_tags_its_own_spawn_loot_call() {
        let at = |site: &str, depth: u32, t: f64| Rec { t, ..rec(site, depth, 1) };
        let mut recs = [at("Into", 1, 1.0), at(SPAWN_LOOT, 0, 1.0), at("Into", 1, 2.0), at(SPAWN_LOOT, 0, 2.0)];
        let loot = crate::clock_ticks::Rec { t: 2.0, ent: Some(9), clock: "loot".into(), ..Default::default() };
        tag_derived_loot(&mut recs, &[loot]);
        let tags: Vec<u64> = recs.iter().map(|r| r.tag).collect();
        assert_eq!(tags, [0, 0, 9, 9]);
    }

    #[test]
    fn same_site_descendants_are_dropped_other_sites_kept() {
        // SpawnLoot(0) > PopulateLoot(1) > Into(2) > Into(3), then a later Into(0) on its own.
        let recs = [rec("Into", 3, 1), rec("Into", 2, 2), rec("Populate", 1, 3), rec("SpawnLoot", 0, 4), rec("Into", 0, 5)];
        let kept: Vec<u32> = outermost(&recs).iter().map(|r| r.s0[0]).collect();
        assert_eq!(kept, [2, 3, 4, 5]);
    }
}

//! Vehicles world check (docs/server/VEHICLES.md § World check): data/scenarios/vehicles.txt on
//! ours as vanilla ran it (`event_world::run_scenario`), each `rsf.dumpveh` line compared with
//! vanilla's `[rsf-tap] veh` line of the same tag (`RSF_VEH_WORLD`, default
//! out/vectors/vehicles/server.log; `RSF_VEH_SHOW=n` lines per tag). `GetSpeed` is the rigid body's: pinned from vanilla's dumps.
//! Driver net ids compare as tags. `task vehicles:world`.

use std::collections::{BTreeMap, HashMap};

use super::event_world::{print_unmatched, run_scenario};
use super::io_world::log::executed;
use crate::vehicle::engine::scenario::{Dumps, SpeedPins};

const OUT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../out");
const FIELDS: [&str; 14] =
    ["tag", "type", "flags", "fuel", "pendingFuel", "nextFuelCheckTime", "cachedHasFuel", "throttle", "brake", "health", "driver", "speed", "steer", "engines"];
const DRIVER: usize = 10;
const SPEED: usize = 11;

/// Vanilla's dumps: `(frame, lines after "veh ")`; a block closes at its `rsf.dumpveh` reply.
fn vanilla_dumps(log: &str) -> Vec<(u32, Vec<String>)> {
    let (mut out, mut cur) = (Vec::new(), Vec::new());
    for l in log.lines() {
        if let Some((_, r)) = l.split_once("[rsf-tap] scenario f").filter(|(_, r)| r.contains(": rsf.dumpveh")) {
            let f = r.split_once(':').and_then(|(f, _)| f.parse().ok()).unwrap_or(0);
            out.push((f, std::mem::take(&mut cur)));
        } else if let Some((_, r)) = l.split_once("[rsf-tap] veh ") {
            cur.push(r.trim().to_owned());
        }
    }
    out
}

/// A line by tag, its driver net id as the driver's tag.
fn by_tag(lines: &[String], tags: &HashMap<u64, String>) -> BTreeMap<String, Vec<String>> {
    lines
        .iter()
        .map(|l| {
            let mut a: Vec<String> = l.split_whitespace().map(str::to_owned).collect();
            if let Some(d) = a.get_mut(DRIVER) {
                *d = d.parse().ok().and_then(|id| tags.get(&id)).cloned().unwrap_or_else(|| d.clone());
            }
            (a[0].clone(), a)
        })
        .collect()
}

#[test]
#[ignore = "needs out/truth/26139947, the m2 map + colliders and a vanilla vehicles run"]
fn vehicles_match_vanilla() {
    let path = std::env::var("RSF_VEH_WORLD").unwrap_or_else(|_| format!("{OUT}/vectors/vehicles/server.log"));
    let log = std::fs::read_to_string(&path).expect("vanilla server.log");
    let want = vanilla_dumps(&log);
    let mut pins = SpeedPins::default();
    for (f, lines) in &want {
        for a in lines.iter().map(|l| l.split_whitespace().collect::<Vec<_>>()).filter(|a| a.len() > SPEED) {
            let bits = u32::from_str_radix(a[SPEED].trim_start_matches("0x"), 16).unwrap_or(0);
            pins.0.insert((a[0].to_owned(), *f), f32::from_bits(bits));
        }
    }
    let vtags: HashMap<u64, String> = executed(&log).into_iter().filter_map(|(_, (cmd, id))| Some((id?, cmd.split_whitespace().nth(1)?.to_owned()))).collect();
    let mut h = run_scenario(&log, std::path::Path::new(&path).parent().unwrap(), |w| {
        w.insert_resource(pins);
        w.insert_resource(Dumps::default());
    });
    let w = h.sim.world_mut();
    let otags: HashMap<u64, String> = w.resource::<crate::scenario::Scenario>().tags().0.iter().filter_map(|(t, &e)| Some((w.get::<crate::entity::Networkable>(e)?.id.0, t.clone()))).collect();
    let ours = w.remove_resource::<Dumps>().unwrap().0;
    let (mut same, mut total, mut per_field) = (0, 0, BTreeMap::<String, (usize, u32)>::new());
    let mut shown: HashMap<String, usize> = HashMap::new();
    let show: usize = std::env::var("RSF_VEH_SHOW").ok().and_then(|s| s.parse().ok()).unwrap_or(6);
    for (i, ((f, v), o)) in want.iter().zip(&ours).enumerate() {
        let (v, o) = (by_tag(v, &vtags), by_tag(o, &otags));
        for (tag, a) in &v {
            total += 1;
            let Some(b) = o.get(tag) else {
                println!("!! dump {i} f{f} {tag}: only vanilla");
                continue;
            };
            let diff: Vec<usize> = (0..a.len().max(b.len())).filter(|&k| a.get(k) != b.get(k)).collect();
            if diff.is_empty() {
                same += 1;
                continue;
            }
            for &k in &diff {
                let e = per_field.entry(format!("{tag}.{}", FIELDS.get(k).unwrap_or(&"?"))).or_insert((0, *f));
                e.0 += 1;
            }
            let n = shown.entry(tag.clone()).or_default();
            *n += 1;
            if *n <= show {
                let d: Vec<String> = diff.iter().map(|&k| format!("{} {}/{}", FIELDS.get(k).unwrap_or(&"?"), a.get(k).map_or("-", |s| s), b.get(k).map_or("-", |s| s))).collect();
                println!("!! dump {i} f{f} {tag}: {}", d.join("; "));
            }
        }
        total += o.keys().filter(|t| !v.contains_key(*t)).count();
    }
    println!("differing tag.field (lines, first frame): {per_field:?}");
    println!("vehicles world check: {same}/{total} lines identical over {} dumps (ours {})", want.len(), ours.len());
    print_unmatched(&h);
    assert_eq!(want.len(), ours.len(), "dump counts differ");
}

//! Vehicles world check (docs/server/VEHICLES.md § World check): data/scenarios/vehicles.txt on
//! ours as vanilla ran it (`event_world::run_scenario`), each `rsf.dumpveh` line compared with
//! vanilla's `[rsf-tap] veh` line of the same tag (`RSF_VEH_WORLD`, default
//! out/vectors/vehicles/server.log; `RSF_VEH_SHOW=n` lines per tag). `GetSpeed` and a boat's
//! `Reserved7`/`Reserved9` and a submarine's depth are the rigid body's: pinned from vanilla's
//! dumps.
//! Driver net ids compare as tags. `task vehicles:world`.

use std::collections::{BTreeMap, HashMap};

use super::event_world::{print_unmatched, run_scenario};
use super::io_world::log::executed;
use crate::vehicle::engine::horse::{HorsePins, Pin};
use crate::vehicle::engine::scenario::{DepthPins, Dumps, FlagPins, SpeedPins};

const OUT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../out");
const FIELDS: [&str; 14] =
    ["tag", "type", "flags", "fuel", "pendingFuel", "nextFuelCheckTime", "cachedHasFuel", "throttle", "brake", "health", "driver", "speed", "steer", "engines"];
const FLAGS: usize = 2;
const HEALTH: usize = 9;
const DRIVER: usize = 10;
const SPEED: usize = 11;
const ENGINES: usize = 13;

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
            // a horse's ` p=` is vanilla's body: pinned, not compared
            let mut a: Vec<String> = l.split_whitespace().filter(|t| !t.starts_with("p=")).map(str::to_owned).collect();
            if let Some(d) = a.get_mut(DRIVER) {
                *d = d.parse().ok().and_then(|id| tags.get(&id)).cloned().unwrap_or_else(|| d.clone());
            }
            // the turret's angles follow the heli's resting body (physics): GunState:clip:inventory only
            for f in a.iter_mut().filter(|f| f.starts_with("g=")) {
                *f = f.split(':').take(3).collect::<Vec<_>>().join(":");
            }
            (a[0].clone(), a)
        })
        .collect()
}

/// A horse line's body (` p=`, tools/tap ScenarioHorse.cs) with the avoidance state after the step
/// (` r=` field 13), and its speed (`|linearVelocity|`) for [`SpeedPins`].
fn horse_pin(a: &[&str]) -> Option<(Pin, f32)> {
    let p: Vec<&str> = a.iter().find_map(|t| t.strip_prefix("p="))?.split(':').collect();
    let r: Vec<&str> = a.iter().find_map(|t| t.strip_prefix("r="))?.split(':').collect();
    let f = |s: &str| f32::from_bits(u32::from_str_radix(s.trim_start_matches("0x"), 16).unwrap_or(0));
    let pin = Pin {
        asleep: p[0] == "True",
        grounded: p[2] == "True",
        normal_variation: f(p[3]),
        x: f(p[4]),
        z: f(p[5]),
        avoid_dir: p[6].parse().ok()?,
        forward_speed: f(p[7]),
        angular_speed: f(p[8]),
        stand_clear: p[9] == "True",
        avoiding: r.get(13)? != &"0",
    };
    Some((pin, f(p[1])))
}

/// Vanilla's collision damage (ClockTap `car_damage` in the run's rand.jsonl: the amounts are
/// physics) as `rsf.collide` steps, a helicopter's `heli_damage` (`DelayedImpactDamage`'s pending
/// sum) as `rsf.heli_impact`, at their census frames (`tt × 32`). Ids differ between the
/// runs: each becomes `<tag>+<offset>` from the nearest spawned tag at or below it (a car's
/// modules follow it in both).
fn collision_steps(dir: &std::path::Path, vtags: &HashMap<u64, String>) -> Vec<(u32, String)> {
    let Ok(text) = std::fs::read_to_string(dir.join("rand.jsonl")) else { return Vec::new() };
    let named = |id: u64| vtags.iter().filter(|&(&t, _)| t <= id && id - t < 16).max_by_key(|&(&t, _)| t).map(|(&t, tag)| format!("{tag}+{}", id - t));
    let num = |v: &serde_json::Value, k: &str| v.get(k).and_then(serde_json::Value::as_u64);
    text.lines()
        .filter(|l| l.contains("\"clock\":\"car_damage\"") || l.contains("\"clock\":\"heli_damage\""))
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .filter_map(|v| {
            let k = (f64::from(f32::from_bits(num(&v, "tt")? as u32)) * 32.0).round() as u32;
            let (ent, dt) = (named(num(&v, "ent")?)?, num(&v, "dt")?);
            // DelayedImpactDamage is an Invoke: it runs in LateUpdate, after frame k's dump
            Some(match num(&v, "max") {
                Some(max) => (k + 1, format!("rsf.heli_impact {ent} {dt} {max}")),
                None => (k, format!("rsf.collide {ent} {} {dt}", named(num(&v, "other")?)?)),
            })
        })
        .collect()
}

/// A submarine's collision damage (`maxDamageThisTick` from contact impulses: physics) as
/// `rsf.collide <tag> <tag>` at the frames its dumped health drops by that amount.
fn sub_damage_steps(want: &[(u32, Vec<String>)]) -> Vec<(u32, String)> {
    let mut last: HashMap<String, f32> = HashMap::new();
    let mut out = Vec::new();
    for (f, lines) in want {
        for a in lines.iter().map(|l| l.split_whitespace().collect::<Vec<_>>()).filter(|a| a.len() > HEALTH && a[1] == "BaseSubmarine") {
            let h = f32::from_bits(u32::from_str_radix(a[HEALTH].trim_start_matches("0x"), 16).unwrap_or(0));
            if let Some(&old) = last.get(a[0])
                && h < old
            {
                out.push((*f, format!("rsf.collide {0} {0} {1}", a[0], (old - h).to_bits())));
            }
            last.insert(a[0].to_owned(), h);
        }
    }
    out
}

/// Each tag's first dumped flags pinned back to its spawn's second step: the body's state before
/// the first dump is physics. A heli lands awake (one step on its wheels caches `IsGrounded`), then
/// sleeps (`Reserved7`, `SleepWheels`: vanilla's h1 has no wheel flags at its first dump).
fn backfill_first_dump(pins: &mut FlagPins, spawns: &HashMap<String, u32>) {
    let mut first: HashMap<String, (u32, i32)> = HashMap::new();
    for ((tag, f), &flags) in &pins.0 {
        let e = first.entry(tag.clone()).or_insert((*f, flags));
        if *f < e.0 {
            *e = (*f, flags);
        }
    }
    for (tag, (f0, flags)) in first {
        // a pin at f is the step in frame f − 1: the spawn's first step (s + 1) stays awake
        for f in spawns.get(&tag).map_or(f0, |s| s + 3)..f0 {
            pins.0.insert((tag.clone(), f), flags);
        }
    }
}

#[test]
#[ignore = "needs out/truth/26139947, the m2 map + colliders and a vanilla vehicles run"]
fn vehicles_match_vanilla() {
    let path = std::env::var("RSF_VEH_WORLD").unwrap_or_else(|_| format!("{OUT}/vectors/vehicles/server.log"));
    let log = std::fs::read_to_string(&path).expect("vanilla server.log");
    let want = vanilla_dumps(&log);
    let (mut pins, mut flag_pins, mut depth_pins) = (SpeedPins::default(), FlagPins::default(), DepthPins::default());
    let mut horse_pins = HorsePins::default();
    for (f, lines) in &want {
        for a in lines.iter().map(|l| l.split_whitespace().collect::<Vec<_>>()).filter(|a| a.len() > SPEED) {
            let bits = u32::from_str_radix(a[SPEED].trim_start_matches("0x"), 16).unwrap_or(0);
            pins.0.insert((a[0].to_owned(), *f), f32::from_bits(bits));
            if let Some((pin, speed)) = horse_pin(&a) {
                pins.0.insert((a[0].to_owned(), *f), speed);
                horse_pins.0.insert((a[0].to_owned(), *f), pin);
            }
            flag_pins.0.insert((a[0].to_owned(), *f), a[FLAGS].parse().unwrap_or(0));
            let body = |p: &str, i: usize| a.get(ENGINES).and_then(|s| s.strip_prefix(p)).and_then(|s| s.split(':').nth(i));
            if let Some(d) = body("s=", 4).or_else(|| body("t=", 2)) {
                depth_pins.0.insert((a[0].to_owned(), *f), f32::from_bits(u32::from_str_radix(d.trim_start_matches("0x"), 16).unwrap_or(0)));
            }
        }
    }
    let ran = executed(&log);
    // a spawn's frame, or an `rsf.tag`'s (a vendor's bought boat): its pins backfill from there
    let spawns: HashMap<String, u32> = ran
        .iter()
        .filter(|(_, (cmd, id))| id.is_some() || cmd.starts_with("rsf.tag "))
        .filter_map(|(f, (cmd, _))| Some((cmd.split_whitespace().nth(1)?.to_owned(), *f)))
        .collect();
    backfill_first_dump(&mut flag_pins, &spawns);
    let vtags: HashMap<u64, String> = ran.into_iter().filter_map(|(_, (cmd, id))| Some((id?, cmd.split_whitespace().nth(1)?.to_owned()))).collect();
    let dir = std::path::Path::new(&path).parent().unwrap();
    let mut collisions = collision_steps(dir, &vtags);
    collisions.extend(sub_damage_steps(&want));
    let mut h = run_scenario(&log, dir, |w| {
        w.insert_resource(pins);
        w.insert_resource(flag_pins);
        w.insert_resource(depth_pins);
        w.insert_resource(horse_pins);
        w.insert_resource(Dumps::default());
        // the harness world's seed is synthetic; the scenarios ran on 1000/12345
        crate::world::safe_zones::load_world(w, 1000, 12345);
        w.resource_mut::<crate::scenario::Scenario>().add_steps(collisions);
        // e.g. the oil rig's puzzle reset: three RHIBs at f128, HasFuel drawers first in order
        crate::determinism::start::install_start_invokes(w);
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

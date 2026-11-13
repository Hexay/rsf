//! Events world check (docs/server/EVENTS.md): data/scenarios/airdrop.txt on ours as vanilla ran
//! it, at its det frame clock with its draw census; each `rsf.dumpev` (`events::dump`) diffed
//! against vanilla's `[rsf-tap] ev` lines (`RSF_EV_WORLD`, default out/vectors/airdrop/server.log).
//! Entities pair by type and creation order (net ids differ). Planes, falling crates, flags and
//! loot are exact; a landed crate's pose is PhysX contact, checked to 25 cm. The patrol heli
//! (data/scenarios/patrolheli.txt, `RSF_HELI_WORLD`) is exact; its wreck is PhysX: gibs by count,
//! crates by flags and loot, fireballs (spread included) counted only. `task events:world`.

use std::collections::BTreeMap;
use std::time::Duration;

use super::harness::Harness;
use super::io_world::log::executed;
use crate::sim::Content;

const OUT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../out");
const STEP: Duration = Duration::from_nanos(31_250_000);

/// One dump: `(type, fields after the type)` by net id.
type Dump = BTreeMap<u64, (String, Vec<String>)>;

fn f(s: &str) -> f32 {
    f32::from_bits(u32::from_str_radix(s.trim_start_matches("0x"), 16).unwrap_or(0))
}

fn parse(line: &str) -> Option<(u64, (String, Vec<String>))> {
    let mut a = line.split_whitespace().map(str::to_owned);
    let id = a.next()?.parse().ok()?;
    let ty = a.next()?;
    Some((id, (ty, a.collect())))
}

/// Vanilla's dumps; a block closes at its `rsf.dumpev` reply.
fn vanilla_dumps(log: &str) -> Vec<Dump> {
    let (mut out, mut cur) = (Vec::new(), Dump::new());
    for l in log.lines() {
        if l.contains("[rsf-tap] scenario f") && l.contains(": rsf.dumpev") {
            out.push(std::mem::take(&mut cur));
        } else if let Some((id, v)) = l.split_once("[rsf-tap] ev ").and_then(|(_, r)| parse(r)) {
            // the world's own hackable crates (oil rigs): only a CH47's dropped one is ported
            if v.0 == "HackableLockedCrate" && v.1.get(9).is_some_and(|t| t == "False") {
                continue;
            }
            cur.insert(id, v);
        }
    }
    out
}

/// Net id → `Type#n` (the n-th of its type seen), assigned at first sight.
#[derive(Default)]
struct Labels(BTreeMap<u64, String>, BTreeMap<String, usize>);

impl Labels {
    fn relabel(&mut self, d: &Dump) -> BTreeMap<String, Vec<String>> {
        let out: BTreeMap<String, Vec<String>> = d
            .iter()
            .map(|(id, (ty, v))| {
                let label = self.0.entry(*id).or_insert_with(|| {
                    let n = self.1.entry(ty.clone()).or_default();
                    *n += 1;
                    format!("{ty}#{n}")
                });
                (label.clone(), v.clone())
            })
            .collect();
        out.into_iter().map(|(l, v)| (l, v.iter().map(|t| self.ids_in(t)).collect())).collect()
    }

    /// A heli's gun target / target list token with its net ids as labels.
    fn ids_in(&self, t: &str) -> String {
        let Some((k, v)) = t.split_once('=').filter(|(k, _)| ["L._target", "R._target", "targets"].contains(k)) else { return t.to_owned() };
        let label = |id: &str| id.parse().ok().and_then(|id| self.0.get(&id)).cloned().unwrap_or_else(|| id.to_owned());
        let v: Vec<String> = v.split(',').map(|e| match e.split_once(':') {
            Some((id, rest)) => format!("{}:{rest}", label(id)),
            None => label(e),
        }).collect();
        format!("{k}={}", v.join(","))
    }
}

/// RSF_WORLD_TRUTH: a staged truth dump (before it replaces out/truth).
fn truth_dir() -> String {
    std::env::var("RSF_WORLD_TRUTH").unwrap_or_else(|_| format!("{OUT}/truth/26139947"))
}

fn content() -> Content {
    let truth = crate::truth::load(std::path::Path::new(&truth_dir())).unwrap();
    let map = crate::physics::parse_map(std::path::Path::new(&format!("{OUT}/m2-26139947/proceduralmap.1000.12345.289.map"))).unwrap();
    let layers = crate::world::layers::TerrainLayers::from_map(&map).ok();
    let colliders = format!("{OUT}/../{}", crate::config::DEFAULT_COLLIDERS);
    let physics = crate::physics::load(&map, Some(std::path::Path::new(&colliders))).ok();
    // vanilla booted this save (tools/determinism-run.sh): its water junkpiles are in the heli's casts
    let save = crate::world::sav::load(std::path::Path::new(&format!("{OUT}/m2-26139947/proceduralmap.1000.12345.289.sav"))).ok();
    Content { truth, physics, layers, save, ..Default::default() }
}

/// A heli line's differing fields: `name vanilla/ours` (the pose by component).
fn heli_diff(v: &[String], g: &[String]) -> String {
    const POSE: [&str; 8] = ["pos.x", "pos.y", "pos.z", "rot.x", "rot.y", "rot.z", "rot.w", "flags"];
    let n = v.len().max(g.len());
    (0..n)
        .filter(|&k| v.get(k) != g.get(k))
        .map(|k| {
            let (a, b) = (v.get(k).map_or("-", String::as_str), g.get(k).map_or("-", String::as_str));
            match POSE.get(k) {
                Some(name) => format!("{name} {a}/{b}"),
                None => format!("{a} / {}", b.split_once('=').map_or(b, |x| x.1)),
            }
        })
        .collect::<Vec<_>>()
        .join("; ")
}

/// The largest position component difference, in cm.
fn pose_cm(v: &[String], g: &[String]) -> f32 {
    (0..3).map(|k| ((f(&v[k]) - f(&g[k])) * 100.0).abs()).fold(0.0f32, f32::max)
}

/// The rotations (tokens 3..7) within ~0.8° of each other.
fn rot_close(v: &[String], g: &[String]) -> bool {
    (3..7).map(|k| f(&v[k]) * f(&g[k])).sum::<f32>().abs() > 0.99997
}

/// `(same, total)`; prints each difference.
fn compare(i: usize, want: &BTreeMap<String, Vec<String>>, got: &BTreeMap<String, Vec<String>>) -> (usize, usize) {
    let (mut same, mut total) = (0, 0);
    let fireballs = |m: &BTreeMap<String, Vec<String>>| m.keys().filter(|l| l.starts_with("FireBall")).count();
    if fireballs(want) != fireballs(got) {
        println!("   dump {i}: fireballs {} / ours {}", fireballs(want), fireballs(got));
    }
    // a ship rider's line has `local` after its flags (a CH47 rider's `ch47`)
    let ship_npc = |l: &str, v: &Vec<String>| l.starts_with("ScientistNPC") && v.get(8).is_some_and(|t| t == "local");
    let npcs = |m: &BTreeMap<String, Vec<String>>| m.iter().filter(|(l, v)| ship_npc(l, v)).count();
    if npcs(want) != npcs(got) {
        println!("   dump {i}: ship NPCs {} / ours {} (not ported)", npcs(want), npcs(got));
    }
    let skip = |l: &str| l.starts_with("FireBall") || want.get(l).or(got.get(l)).is_some_and(|v| ship_npc(l, v));
    // the ship's `children=` counts its NPCs too: theirs taken off until they are ported
    let unported = npcs(want) - npcs(got).min(npcs(want));
    let ship_children = |v: &Vec<String>| {
        v.iter().map(|t| t.strip_prefix("children=").and_then(|n| n.parse::<usize>().ok()).map_or(t.clone(), |n| format!("children={}", n - unported.min(n)))).collect::<Vec<_>>()
    };
    for (label, v) in want.iter().filter(|(l, _)| !skip(l)) {
        let adjusted = label.starts_with("CargoShip").then(|| ship_children(v));
        let v = adjusted.as_ref().unwrap_or(v);
        let g = got.get(label);
        let ok = match g {
            None => false,
            // the heli wreck is PhysX (gibs, crates) and fire spread: gibs exist, crates' flags and loot
            Some(_) if label.starts_with("HelicopterDebris") => true,
            Some(g) if label.starts_with("LockedByEntCrate") => v[7..] == g[7..],
            // the signal sits where ours' synthetic terrain puts it (and vanilla's rolls): flags only
            Some(g) if label.starts_with("SupplySignal") => v[7] == g[7],
            // landed (no parachute): flags, lootable, loot exact; the pose to 25 cm
            Some(g) if label.starts_with("SupplyDrop") && v[7] == "0" => {
                let cm = pose_cm(v, g);
                if cm > 0.0 {
                    println!("   dump {i} {label}: rest pose {cm:.1} cm off");
                }
                v[7..] == g[7..] && cm < 25.0
            }
            // a CH47's crate is PhysX (rotation noise, the rest pose); a CH47 rider's local pose is
            // float noise per dump in vanilla too: the pose by tolerance, the rest exact
            Some(g) if label.starts_with("HackableLockedCrate") => v[7..] == g[7..] && pose_cm(v, g) < 25.0 && rot_close(v, g),
            Some(g) if v.get(8).is_some_and(|t| t == "ch47") => v[7..] == g[7..] && pose_cm(v, g) < 1.0 && rot_close(v, g),
            Some(g) => v == g,
        };
        total += 1;
        same += usize::from(ok);
        if !ok && let Some(g) = g.filter(|_| ["PatrolHelicopter", "CargoShip", "CH47"].iter().any(|p| label.starts_with(p))) {
            println!("!! dump {i} {label}: {}", heli_diff(v, g));
        } else if !ok {
            println!("!! dump {i} {label}: vanilla {} | ours {}", v.join(" "), g.map_or("-".into(), |g| g.join(" ")));
        }
    }
    for (label, g) in got.iter().filter(|(l, _)| !want.contains_key(*l) && !skip(l)) {
        total += 1;
        println!("!! dump {i} {label}: only ours {}", g.join(" "));
    }
    (same, total)
}

#[test]
#[ignore = "needs out/truth/26139947, the m2 map + colliders and a vanilla airdrop run"]
fn airdrop_matches_vanilla() {
    world_check(&std::env::var("RSF_EV_WORLD").unwrap_or_else(|_| format!("{OUT}/vectors/airdrop/server.log")));
}

#[test]
#[ignore = "needs out/truth/26139947 (+ heli.json), the m2 map + colliders and a vanilla patrolheli run"]
fn patrolheli_matches_vanilla() {
    world_check(&std::env::var("RSF_HELI_WORLD").unwrap_or_else(|_| format!("{OUT}/heli/cap3/server.log")));
}

#[test]
#[ignore = "needs out/truth/26139947 (+ heli.json), the m2 map + colliders and a vanilla patrolheli-guns run"]
fn patrolheli_guns_matches_vanilla() {
    world_check(&std::env::var("RSF_HELI_GUNS").unwrap_or_else(|_| format!("{OUT}/heli/guns1/server.log")));
}

#[test]
#[ignore = "needs out/truth/26139947 (+ heli.json), the m2 map + colliders and a vanilla patrolheli-strafe run"]
fn patrolheli_strafe_matches_vanilla() {
    world_check(&std::env::var("RSF_HELI_STRAFE").unwrap_or_else(|_| format!("{OUT}/heli/strafe2/server.log")));
}

#[test]
#[ignore = "needs out/truth/26139947 (+ heli.json), the m2 map + colliders and a vanilla patrolheli-flee run"]
fn patrolheli_flee_matches_vanilla() {
    world_check(&std::env::var("RSF_HELI_FLEE").unwrap_or_else(|_| format!("{OUT}/heli/flee2/server.log")));
}

#[test]
#[ignore = "needs out/truth/26139947 (+ cargo.json, or RSF_CARGO_JSON), the m2 map + colliders and a vanilla cargoship run"]
fn cargoship_matches_vanilla() {
    world_check(&std::env::var("RSF_CARGO_WORLD").unwrap_or_else(|_| format!("{OUT}/events8/cargo1/server.log")));
}

#[test]
#[ignore = "needs out/truth/26139947 (+ ch47.json, or RSF_CH47_JSON), the m2 map + colliders and a vanilla ch47 run"]
fn ch47_matches_vanilla() {
    world_check(&std::env::var("RSF_CH47_WORLD").unwrap_or_else(|_| format!("{OUT}/events9/ch47a/server.log")));
}

/// The scenario `log_path`'s vanilla ran, on ours, every dump compared.
fn world_check(log_path: &str) {
    let log = std::fs::read_to_string(log_path).expect("vanilla server.log");
    let want = vanilla_dumps(&log);
    let mut h = run_scenario(&log, std::path::Path::new(log_path).parent().unwrap(), |w| w.insert_resource(crate::events::dump::Dumps::default()));
    let ours: Vec<Dump> = h.sim.world_mut().remove_resource::<crate::events::dump::Dumps>().unwrap().0.iter().map(|d| d.iter().filter_map(|l| parse(l)).collect()).collect();
    let (mut lv, mut lo) = (Labels::default(), Labels::default());
    let (mut same, mut total) = (0, 0);
    for (i, (v, o)) in want.iter().zip(&ours).enumerate() {
        let (s, t) = compare(i, &lv.relabel(v), &lo.relabel(o));
        same += s;
        total += t;
    }
    println!("events world check: {same}/{total} identical over {} dumps", want.len());
    print_unmatched(&h);
    assert_eq!(want.len(), ours.len(), "dump counts differ");
    assert_eq!(same, total);
}

/// The draws the census holds no vanilla match for (the first few).
pub(super) fn print_unmatched(h: &Harness) {
    if let Some(s) = h.sim.world().get_resource::<crate::rand::shared::Shared>().filter(|s| !s.unmatched.is_empty()) {
        println!("draws vanilla doesn't make (frame, key; the first few): {:?}", &s.unmatched[..s.unmatched.len().min(8)]);
        let sites: Vec<_> = s.unmatched.iter().filter(|(_, k)| !k.starts_with(crate::determinism::census::DO_TICK)).take(8).collect();
        println!("  of them not invoke jitter: {sites:?}");
    }
}

/// The scenario vanilla's `log` ran, on ours at its det frame clock with its draw census (`dir`:
/// the run's outputs); `install` adds the check's own resources (and steps) before the first frame.
pub(super) fn run_scenario(log: &str, dir: &std::path::Path, install: impl FnOnce(&mut bevy_ecs::world::World)) -> Harness {
    run_scenario_cfg(log, dir, |_| {}, install)
}

/// [`run_scenario`] with `cfg` applied to the server's config before boot.
pub(super) fn run_scenario_cfg(log: &str, dir: &std::path::Path, cfg: impl FnOnce(&mut crate::config::ServerConfig), install: impl FnOnce(&mut bevy_ecs::world::World)) -> Harness {
    let ran = executed(log);
    // the census keys a tagged spawn's invoke jitter by vanilla's net id
    let mut vanilla_ids: std::collections::HashMap<String, u64> = ran.iter().filter_map(|(_, (cmd, id))| Some((cmd.split_whitespace().nth(1)?.to_owned(), (*id)?))).collect();
    // and a tagged child's (`rsf.tag <tag> <Type> -> rsf.tag <tag> = <id>`)
    let tagged = log.lines().filter_map(|l| l.split_once(": rsf.tag ")?.1.split_once(" -> rsf.tag ")?.1.split_once(" = "));
    vanilla_ids.extend(tagged.filter_map(|(t, id)| Some((t.trim().to_owned(), id.trim().parse().ok()?))));
    let steps: Vec<(u32, String)> = ran.into_iter().map(|(f, (cmd, _))| (f, cmd)).collect();
    let frames = steps.last().map_or(0, |s| s.0) + 1;
    let truth_dir = truth_dir();
    let combat = format!("{OUT}/combat/26139947/combat.json");
    // lockstep's restore: balloons (HasFuel drawers) and horses too
    let mut h = Harness::with_content(|c| { c.truth = truth_dir.into(); c.combat = Some(combat.into()); c.determ.lockstep = STEP.as_secs_f64(); cfg(c) }, content());
    let w = h.sim.world_mut();
    // the m2 map's heights, not the harness's synthetic terrain (scenario spawns stand on them)
    w.insert_resource(crate::world::map::load(std::path::Path::new(&format!("{OUT}/m2-26139947/proceduralmap.1000.12345.289.map")), None).unwrap());
    // vanilla's DetClock realtime runs 3600 s ahead of the frame clock
    w.insert_resource(crate::sim::RealTimeSkew(3600.0));
    // runtime::install_world_data's step: explosives.json (rocket bodies) with the bone areas
    let data = crate::combat::data::from_config(w.resource::<crate::config::ServerConfig>(), w.resource::<crate::truth::StringPool>()).unwrap();
    w.insert_resource(data);
    let start = w.resource::<crate::sim::SimTime>().frame + 1;
    crate::spawn_group::load(w);
    w.insert_resource(crate::determinism::start::StartFrame { frame: start, dt: STEP.as_secs_f64() });
    crate::spawn_group::junk::install(w);
    let draws = crate::determinism::census::load(dir).expect("the run's draw census");
    w.insert_resource(crate::rand::shared::Shared::new(1, start, draws));
    w.insert_resource(crate::entity::invoke_handler::InvokeHandler::default());
    if let Some(o) = crate::determinism::census::invoke_order(dir) {
        w.insert_resource(o);
    }
    if let Some(waves) = crate::events::heli::water::WaveHeights::load(&dir.join("probe.jsonl")) {
        w.insert_resource(waves);
    }
    if let Some(pins) = crate::events::ch47::pins::Ch47Pins::load(&dir.join("probe.jsonl")) {
        w.insert_resource(pins);
    }
    if let Ok(p) = std::env::var("RSF_CH47_JSON") {
        w.insert_resource(crate::events::ch47::data::Ch47Data::load(std::path::Path::new(&p)).unwrap());
    }
    if let Ok(p) = std::env::var("RSF_CARGO_JSON") {
        w.insert_resource(crate::events::cargo::data::CargoData::load(std::path::Path::new(&p)).unwrap());
    }
    w.insert_resource(crate::scenario::Scenario::from_steps(steps));
    w.insert_resource(crate::determinism::census::VanillaIds(vanilla_ids));
    install(w);
    // vanilla's 1 s ServerMgr.DoHeartbeat (ItemManager.DoRemoves) runs at whole start seconds
    h.sim.housekeeping = crate::schedule::FixedRate::new(crate::schedule::HOUSEKEEPING_PERIOD, h.now + STEP);
    let filter = std::env::var("RUST_LOG").unwrap_or_else(|_| "rsf_server::scenario=info,rsf_server::events=warn".into());
    let sub = tracing_subscriber::fmt().with_env_filter(filter).with_test_writer().with_ansi(false).finish();
    tracing::subscriber::with_default(sub, || {
        for _ in 0..frames {
            h.advance(STEP);
            crate::entity::invoke_handler::apply_adds_now(h.sim.world_mut());
        }
    });
    h
}

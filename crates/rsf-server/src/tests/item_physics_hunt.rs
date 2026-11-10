//! Our sphere against vanilla's rigidbody for botfarm hunt-3's dropped items, from vanilla's exact
//! launch: the `Item.Drop` probe (`vPos`, `vVelocity` bits, the entity it made) beside the item's
//! networked `EntityPosition`s (`Time.fixedTime` stamps). Per item: the error at the first sample
//! (free flight), the step of the first contact against vanilla's first `PhysImpact`, and the rest
//! error. Run: `cargo test -p rsf-server hunt3_item_trajectories -- --ignored --nocapture`
//! (`HUNT3_SCENARIOS=5,35` to pick windows). Results: docs/physics/PHYSICS.md § Dropped bodies.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader};
use std::path::Path;

use rsf_net::{EntityPosition, Payload, RpcMessage, tap};
use rsf_physics::{QueryFilter, Vec3 as PVec3, v3};

use crate::item_physics::integrate::{Body, step};
use crate::item_physics::{AIR_DRAG, FIXED_DT, ITEM_RADIUS, MASK};

const OUT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../out");
const HUNT: &str = "botfarm/hunt-3";
const MAP: &str = "botfarm/hunt-3/vanilla-1/proceduralmap.2000.2026.289.map";
const COLLIDERS: &str = "physics/26139947/colliders4.bin";

struct Drop {
    id: u64,
    pos: PVec3,
    vel: PVec3,
}

#[derive(Default)]
struct Track {
    /// fixedTime × 1e4 → position.
    positions: BTreeMap<u64, PVec3>,
    first_signal: Option<f64>,
    first_position: Option<f64>,
}

fn bits(v: &serde_json::Value) -> Option<PVec3> {
    let f = |i: usize| u32::from_str_radix(v.get(i)?.as_str()?.trim_start_matches("0x"), 16).ok().map(f32::from_bits);
    Some(v3(f(0)?, f(1)?, f(2)?))
}

fn drops(dir: &Path) -> Vec<Drop> {
    let Ok(file) = std::fs::File::open(dir.join("probe.jsonl")) else { return Vec::new() };
    let mut out = Vec::new();
    for line in BufReader::new(file).lines().map_while(Result::ok).filter(|l| l.contains("\"Item.Drop\"")) {
        let Ok(r) = serde_json::from_str::<serde_json::Value>(&line) else { continue };
        let v = &r["v"];
        if let (Some(pos), Some(vel), Some(id)) = (bits(&v["vPos"]), bits(&v["vVelocity"]), v["ret"].as_u64()) {
            out.push(Drop { id, pos, vel });
        }
    }
    out
}

fn tracks(dir: &Path, ids: &[u64], signal_id: u32) -> BTreeMap<u64, Track> {
    let mut tracks: BTreeMap<u64, Track> = ids.iter().map(|&i| (i, Track::default())).collect();
    let file = std::fs::File::open(dir.join("tap.jsonl")).expect("tap.jsonl");
    for line in BufReader::new(file).lines().map_while(Result::ok) {
        let pos = line.contains("\"EntityPosition\"");
        if !(pos || line.contains("\"RPCMessage\"")) || !line.contains("\"dir\":\"out\"") {
            continue;
        }
        let Ok(r) = tap::parse(&line) else { continue };
        if pos {
            let Ok(p) = EntityPosition::decode(&r.raw) else { continue };
            if let Some(tr) = tracks.get_mut(&p.id) {
                tr.first_position.get_or_insert(r.t);
                tr.positions.insert((f64::from(p.time) * 1e4).round() as u64, v3(p.position.x, p.position.y, p.position.z));
            }
        } else if let Ok(m) = RpcMessage::decode(&r.raw)
            && m.name_id == signal_id
            && m.args.get(..4) == Some(&13i32.to_le_bytes())
            && let Some(tr) = tracks.get_mut(&m.entity)
        {
            tr.first_signal.get_or_insert(r.t);
        }
    }
    tracks
}

#[test]
#[ignore = "needs out/botfarm/hunt-3 (probe.jsonl, tap.jsonl), its map and out/physics/26139947"]
fn hunt3_item_trajectories() {
    let out = Path::new(OUT);
    let map = crate::physics::parse_map(&out.join(MAP)).unwrap();
    let physics = crate::physics::load(&map, Some(&out.join(COLLIDERS))).unwrap();
    let info = crate::world::map::load(&out.join(MAP), None).unwrap();
    let pool = std::fs::read_to_string(out.join("truth/26139947/stringpool.json")).unwrap();
    let signal_id = crate::truth::string_pool(&pool).unwrap()["signalfromserverex"];
    let filter = QueryFilter::mask(MASK);
    let scenarios = std::env::var("HUNT3_SCENARIOS").unwrap_or_else(|_| (1..=40).map(|n| n.to_string()).collect::<Vec<_>>().join(","));
    let (mut flight, mut rest, mut contact_steps) = (Vec::new(), Vec::new(), Vec::new());
    for n in scenarios.split(',') {
        let dir = out.join(HUNT).join(format!("s{n}"));
        let ds = drops(&dir);
        if ds.is_empty() {
            continue;
        }
        let ts = tracks(&dir, &ds.iter().map(|d| d.id).collect::<Vec<_>>(), signal_id);
        for d in &ds {
            let Some(tr) = ts.get(&d.id) else { continue };
            let Some(&t0) = tr.positions.keys().next() else { continue };
            // (fixed steps after the first sample, position)
            let pts: Vec<(usize, PVec3)> = tr
                .positions
                .iter()
                .map(|(&k, &p)| ((((k - t0) as f32 / 1e4) / FIXED_DT).round() as usize, p))
                .filter(|&(s, _)| s < 60)
                .collect();
            let first = pts[0].1;
            let mut body = Body { position: d.pos, velocity: d.vel, radius: ITEM_RADIUS, drag: AIR_DRAG };
            let mut path = Vec::new();
            let mut contact = None;
            for k in 0..(4.0 / FIXED_DT) as usize {
                let s = step(&physics.world, &filter, |x, z| info.height.height(x, z), &mut body, FIXED_DT);
                contact = contact.or(s.contact.map(|_| k + 1));
                path.push(body.position);
            }
            // The spawn falls between fixed steps: align ours to vanilla's first sample.
            let (k0, e0) = (0..4).map(|k| (k, (path[k] - first).length())).min_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
            let free = pts.iter().take_while(|&&(j, _)| contact.is_none_or(|c| k0 + j < c)).map(|&(j, p)| (path[k0 + j] - p).length());
            let free_max = free.fold(e0, f32::max);
            let last = tr.positions.values().next_back().copied().unwrap_or(first);
            let ours_rest = *path.last().unwrap();
            let land = tr.first_signal.zip(tr.first_position).map(|(s, p)| ((s - p) / f64::from(FIXED_DT)).round() as i64 + k0 as i64 + 1);
            let dc = contact.zip(land).map(|(c, l)| c as i64 - l);
            println!(
                "s{n} {:6} v ({:6.2}, {:6.2}, {:6.2}) first {:6.3} m free max {:6.3} m contact Δsteps {:>4} rest {:6.3} m (vanilla rest y {:.3} ours {:.3})",
                d.id, d.vel.x, d.vel.y, d.vel.z, e0, free_max, dc.map_or("-".into(), |x| x.to_string()), (ours_rest - last).length(), last.y, ours_rest.y
            );
            flight.push(free_max);
            rest.push((ours_rest - last).length());
            contact_steps.extend(dc);
        }
    }
    let p = |v: &mut Vec<f32>, q: f32| {
        v.sort_by(f32::total_cmp);
        v.get(((v.len() as f32 * q) as usize).min(v.len().saturating_sub(1))).copied().unwrap_or(0.0)
    };
    let exact = contact_steps.iter().filter(|&&d| d == 0).count();
    println!(
        "{} drops: free-flight error p50 {:.3} p90 {:.3} m; first contact on vanilla's step {exact}/{}; rest error p50 {:.3} p90 {:.3} m",
        flight.len(), p(&mut flight, 0.5), p(&mut flight, 0.9), contact_steps.len(), p(&mut rest, 0.5), p(&mut rest, 0.9)
    );
}

//! Our sphere against vanilla's rigidbody for the 2026-10-27 M5 dropped items: each item's
//! networked positions (`EntityPosition`, stamped with `Time.fixedTime`) and `PhysImpact`
//! signals, beside `integrate::step` from the same start over the same static world.
//! Run: `cargo test -p rsf-server m5_item_trajectories -- --ignored --nocapture`.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader};
use std::path::Path;

use rsf_net::{EntityPosition, Payload, RpcMessage, tap};
use rsf_physics::{QueryFilter, Vec3 as PVec3, v3};

use crate::item_physics::effects::{PhysicsEffects, on_contact};
use crate::item_physics::integrate::{Body, step};
use crate::item_physics::{AIR_DRAG, FIXED_DT, ITEM_RADIUS, MASK};

const OUT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../out");
const CAPTURE: &str = "corpus/2026-10-27-vanilla-m5-realclient-1/tap.jsonl";
const MAP: &str = "m2-26139947/proceduralmap.1000.12345.289.map";
const COLLIDERS: &str = "physics/26139947/colliders4.bin";
/// One item per kind of miss: a tumble's re-contact (8638, 8822), a bounce down rocks (8876), a
/// pile (8904, 8912).
const ITEMS: [u64; 5] = [8638, 8822, 8876, 8904, 8912];
const SIGNAL_EX: &str = "signalfromserverex";

#[derive(Default)]
struct Track {
    /// fixedTime → position.
    positions: BTreeMap<u64, PVec3>,
    /// (capture seconds, argument).
    signals: Vec<(f64, String)>,
    /// Capture seconds of the first `EntityPosition`, and its fixedTime.
    first: Option<(f64, f32)>,
}

fn key(t: f32) -> u64 {
    (f64::from(t) * 1e4).round() as u64
}

fn vanilla(signal_id: u32) -> BTreeMap<u64, Track> {
    let file = std::fs::File::open(Path::new(OUT).join(CAPTURE)).expect("the M5 capture");
    let mut tracks: BTreeMap<u64, Track> = ITEMS.iter().map(|&i| (i, Track::default())).collect();
    for line in BufReader::new(file).lines().map_while(Result::ok) {
        let pos = line.contains("\"EntityPosition\"");
        if !(pos || line.contains("\"RPCMessage\"")) || !line.contains("\"dir\":\"out\"") {
            continue;
        }
        let Ok(r) = tap::parse(&line) else { continue };
        if pos {
            let Ok(p) = EntityPosition::decode(&r.raw) else { continue };
            if let Some(tr) = tracks.get_mut(&p.id) {
                let at = v3(p.position.x, p.position.y, p.position.z);
                tr.first.get_or_insert((r.t, p.time));
                tr.positions.insert(key(p.time), at);
            }
        } else if let Ok(m) = RpcMessage::decode(&r.raw)
            && m.name_id == signal_id
            && let Some(tr) = tracks.get_mut(&m.entity)
            && let Some((13, arg)) = signal(&m.args)
            && !tr.signals.iter().any(|(t, _)| (t - r.t).abs() < 1e-3)
        {
            tr.signals.push((r.t, arg.to_owned()));
        }
    }
    tracks
}

fn signal(args: &[u8]) -> Option<(i32, &str)> {
    let s = i32::from_le_bytes(args.get(..4)?.try_into().ok()?);
    let len = u32::from_le_bytes(args.get(4..8)?.try_into().ok()?) as usize;
    Some((s, std::str::from_utf8(args.get(8..8 + len)?).ok()?))
}

#[test]
#[ignore = "needs out/corpus/2026-10-27-vanilla-m5-realclient-1, out/m2-26139947, out/physics/26139947"]
fn m5_item_trajectories() {
    let out = Path::new(OUT);
    let map = crate::physics::parse_map(&out.join(MAP)).unwrap();
    let physics = crate::physics::load(&map, Some(&out.join(COLLIDERS))).unwrap();
    let info = crate::world::map::load(&out.join(MAP), None).unwrap();
    let pool = std::fs::read_to_string(out.join("truth/26139947/stringpool.json")).unwrap();
    let pool = crate::truth::string_pool(&pool).unwrap();
    let filter = QueryFilter::mask(MASK);
    for (id, tr) in vanilla(pool[SIGNAL_EX]) {
        let pts: Vec<(f32, PVec3)> = tr.positions.iter().map(|(&k, &p)| (k as f32 / 1e4, p)).collect();
        let (Some(&(t0, p0)), Some(&(t1, p1)), Some((c0, f0))) = (pts.first(), pts.get(1), tr.first) else {
            println!("entity {id}: no positions");
            continue;
        };
        // Velocity at t0 from the first two fixed-step samples, gravity's half step removed.
        let dt = t1 - t0;
        let mut v = (p1 - p0) * (1.0 / dt);
        v.y -= 0.5 * crate::item_physics::integrate::GRAVITY * dt;
        let mut body = Body { position: p0, velocity: v, radius: ITEM_RADIUS, drag: AIR_DRAG };
        let mut fx = PhysicsEffects::new(t0 - 0.2);
        let mut ours = Vec::new();
        let mut impacts = Vec::new();
        let end = pts.last().map_or(t0, |p| p.0).min(t0 + 4.0);
        let mut t = t0;
        while t < end {
            let s = step(&physics.world, &filter, |x, z| info.height.height(x, z), &mut body, FIXED_DT);
            t += FIXED_DT;
            if let Some(arg) = on_contact(&mut fx, t, s.contact.is_some(), s.impact, body.position) {
                impacts.push((t - f0, arg));
            }
            ours.push((t, body.position));
        }
        println!("entity {id}: start {p0:?} v {v:?}");
        println!("   +t      vanilla                       ours");
        for (tv, pv) in pts.iter().filter(|p| p.0 <= end) {
            let o = ours.iter().min_by(|a, b| (a.0 - tv).abs().total_cmp(&(b.0 - tv).abs())).map(|o| o.1);
            let o = o.map_or(String::new(), |o| format!("({:8.3}, {:7.3}, {:8.3})", o.x, o.y, o.z));
            println!("  {:6.3}  ({:8.3}, {:7.3}, {:8.3})  {o}", tv - t0, pv.x, pv.y, pv.z);
        }
        let van: Vec<String> = tr.signals.iter().map(|(t, a)| format!("{:+.3} {a}", t - c0)).collect();
        let our: Vec<String> = impacts.iter().map(|(t, a)| format!("{:+.3} {a}", t)).collect();
        println!("  impacts vanilla {van:?}\n  impacts ours    {our:?}");
    }
}

//! One events world check dump, vanilla's against ours, by label (`event_world`).

use std::collections::BTreeMap;

use super::event_world::f;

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
pub(super) fn compare(i: usize, want: &BTreeMap<String, Vec<String>>, got: &BTreeMap<String, Vec<String>>) -> (usize, usize) {
    let (mut same, mut total) = (0, 0);
    let fireballs = |m: &BTreeMap<String, Vec<String>>| m.keys().filter(|l| l.starts_with("FireBall")).count();
    if fireballs(want) != fireballs(got) {
        println!("   dump {i}: fireballs {} / ours {}", fireballs(want), fireballs(got));
        let only = |a: &BTreeMap<String, Vec<String>>, b: &BTreeMap<String, Vec<String>>| a.iter().filter(|(l, v)| l.starts_with("FireBall") && !b.contains_key(*l) && v.len() > 2).map(|(l, v)| format!("{l} {:.2} {:.2} {:.2}", f(&v[0]), f(&v[1]), f(&v[2]))).collect::<Vec<_>>();
        println!("     vanilla only {:?}; ours only {:?}", only(want, got), only(got, want));
    }
    let skip = |l: &str| l.starts_with("FireBall");
    for (label, v) in want.iter().filter(|(l, _)| !skip(l)) {
        let g = got.get(label);
        let ok = match g {
            None => false,
            // the heli wreck is PhysX (gibs, crates) and fire spread: gibs exist, crates' flags and loot
            Some(_) if label.starts_with("HelicopterDebris") => true,
            // captures before ev34 (deepsea3) lack the signal computer's flags and charge
            Some(g) if label.starts_with("ExcavatorSignalComputer") && v.len() < g.len() => g[..v.len()] == v[..],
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
            // a ship NPC's deck hit is ulps off on some of the hull's shapes (EVENTS.md § Cargo ship)
            Some(g) if label.starts_with("ScientistNPC") && v.get(8).is_some_and(|t| t == "local") => {
                v[7..] == g[7..] && pose_cm(v, g) < 1.0 && rot_close(v, g)
            }
            Some(g) => v == g,
        };
        total += 1;
        same += usize::from(ok);
        if !ok && let Some(g) = g.filter(|_| ["PatrolHelicopter", "CargoShip", "CH47", "BradleyAPC", "F15"].iter().any(|p| label.starts_with(p))) {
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

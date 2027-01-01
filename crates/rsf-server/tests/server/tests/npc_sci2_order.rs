//! When in the frame oil rig scientists shoot, read off their random draws: vanilla's guns update
//! after the whole `ServerMgr.Update`, so no FSM draws after a gun has.

use std::collections::BTreeMap;

use serde_json::Value;

use super::npc_sci2_fight::{PLAIN, arena};
use super::npc_targets::FRAME;
use super::npc_throw::ground;
use crate::entity::Transform;
use crate::entity::antihack::teleport;

#[test]
#[ignore = "needs out/m2-26139947-2000, out/truth/26139947, out/physics/26139947 and libRustNative.so"]
fn no_guard_thinks_after_another_shot_in_the_same_frame() {
    let mut a = arena();
    let guards = [0.0, 3.0, -3.0].map(|dz| a.put(PLAIN, dz));
    for _ in 0..30 {
        a.h.advance(FRAME);
    }
    let file = std::env::temp_dir().join(format!("rsf-sci2-order-{}.jsonl", std::process::id()));
    let w = a.h.sim.world_mut();
    crate::rand::log::install(w, Some(&file), 0);
    let t = w.get::<Transform>(guards[0]).unwrap();
    let (sin, cos) = t.rotation.y.to_radians().sin_cos();
    let ahead = ground(w, t.position.x + 8.0 * sin, t.position.z + 8.0 * cos);
    teleport(w, a.awake, ahead);
    for g in guards {
        crate::combat::hurt_call::hurt_amount(w, g, 1.0, crate::combat::damage::BULLET, Some(a.awake), false);
    }
    for _ in 0..600 {
        a.heal_players();
        a.h.advance(FRAME);
    }
    crate::rand::log::flush(a.h.sim.world());
    let log = std::fs::read_to_string(&file).unwrap();
    std::fs::remove_file(&file).unwrap();

    let mut frames: BTreeMap<u64, Vec<String>> = BTreeMap::new();
    for r in log.lines().map(|l| serde_json::from_str::<Value>(l).unwrap()) {
        if let (Some(f), Some(site)) = (r["frame"].as_u64(), r["site"].as_str()) {
            frames.entry(f).or_default().push(site.to_owned());
        }
    }
    let thinks = |s: &String| s.contains("State_DogFight.");
    let shoots = |s: &String| s.contains("NpcShootingComponent.");
    let both: Vec<_> = frames
        .iter()
        .filter_map(|(f, sites)| Some((f, sites.iter().rposition(thinks)?, sites.iter().position(shoots)?)))
        .collect();
    let late: Vec<_> = both.iter().filter(|(_, think, shot)| think > shot).collect();
    println!("{} frames with both, {} with an FSM after a gun", both.len(), late.len());
    assert!(both.len() >= 10, "too few frames tell: {}", both.len());
    assert!(late.is_empty(), "{} of {} frames: {:?}", late.len(), both.len(), &late[..late.len().min(4)]);
}

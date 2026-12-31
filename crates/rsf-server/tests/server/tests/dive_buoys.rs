//! A dive site's marker buoy on a live server: it bobs, turns and says so while a player is near.

use std::time::Duration;

use bevy_ecs::prelude::Entity;
use rsf_net::{EntityPosition, Packet};
use serde_json::json;

use super::harness::{Harness, packets};
use super::sharks::{SEA, booted_with, content_with};
use crate::dive_buoy::UPDATE;
use crate::entity::invoke_handler::is_invoking;
use crate::entity::{Networkable, Transform};
use crate::math::Vec3;

const BUOY: u32 = 2_825_845_166;
const FRAME: Duration = Duration::from_millis(50);

fn booted() -> Harness {
    let entity = json!({"prefabID": BUOY, "path": "assets/prefabs/misc/divesite/oceanwreckbuoy.prefab", "type": "DiveSiteBuoy", "typeChain": ["DiveSiteBuoy", "BaseEntity"],
        "fields": {"InitialSpawnRange": 32.0, "RotationRate": {"x": 0.0, "y": 4.0, "z": 0.0}, "UpdateCullRange": 128.0}});
    let component = json!({"prefabID": BUOY, "$rootScale": {"x": 1.0, "y": 1.0, "z": 1.0},
        "bounds": {"center": {"x": 0.0, "y": 0.486, "z": 0.0}, "extents": {"x": 0.56, "y": 1.78, "z": 0.56}}, "networkRange": "Medium", "components": []});
    booted_with(SEA, content_with(entity, component))
}

fn buoy(h: &mut Harness, at: Vec3) -> Entity {
    let w = h.sim.world_mut();
    let e = crate::entity::spawn::spawn_prefab(w, BUOY, at, Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0)).unwrap();
    crate::lifecycle::server_init(w, e);
    e
}

fn at(h: &Harness, e: Entity) -> Vec3 {
    h.sim.world().get::<Transform>(e).unwrap().position
}

/// The positions of `e` the player is sent over `frames`.
fn told(h: &mut Harness, e: Entity, frames: usize) -> Vec<EntityPosition> {
    let id = h.sim.world().get::<Networkable>(e).unwrap().id.0;
    let mut out = Vec::new();
    for _ in 0..frames {
        let sent = h.advance(FRAME);
        out.extend(packets(&sent, 1).into_iter().filter_map(|p| match p {
            Packet::EntityPosition(p) if p.id == id => Some(*p),
            _ => None,
        }));
    }
    out
}

#[test]
fn a_buoy_near_a_player_bobs_turns_and_is_sent() {
    let mut h = booted();
    let b = buoy(&mut h, Vec3::new(SEA.x + 20.0, -3.0, SEA.z));
    assert_eq!(at(&h, b).y, -3.0, "a player within 32 m: not moved at its start");
    // CheckForNearbyPlayers comes every 5 to 15 s
    let first = told(&mut h, b, 320);
    assert!(!first.is_empty(), "sent once it moves");
    let sent = told(&mut h, b, 200);
    assert!((90..=110).contains(&sent.len()), "every 0.1 s: {}", sent.len());
    for p in &sent {
        // a finished invoke's slot goes to the last one, the position tick (ListDictionary.Remove): it now runs before UpdateMovement
        let bob = ((p.time - FRAME.as_secs_f32()) * 3.0).sin() * 0.075;
        assert!((p.position.y - bob).abs() < 1e-5, "{} at {}, not {bob}", p.position.y, p.time);
        assert_eq!((p.position.x, p.position.z), (SEA.x + 20.0, SEA.z));
    }
    let (a, z) = (sent.first().unwrap(), sent.last().unwrap());
    let turned = (z.rotation.y - a.rotation.y).rem_euclid(360.0) / (z.time - a.time);
    assert!((turned - 4.0).abs() < 0.01, "{turned} degrees a second");
}

#[test]
fn a_buoy_alone_floats_and_stays_still() {
    let mut h = booted();
    let b = buoy(&mut h, Vec3::new(SEA.x + 60.0, -3.0, SEA.z));
    assert!(at(&h, b).y.abs() <= 0.075, "nobody within 32 m: on the water at once, {:?}", at(&h, b));
    assert!(!told(&mut h, b, 320).is_empty(), "within 128 m");
    h.sim.world_mut().get_mut::<Transform>(b).unwrap().position.x += 300.0;
    told(&mut h, b, 320);
    assert!(!is_invoking(h.sim.world(), b, UPDATE), "nobody within 128 m");
    let rest = at(&h, b);
    assert!(told(&mut h, b, 100).is_empty());
    assert_eq!(at(&h, b), rest);
}

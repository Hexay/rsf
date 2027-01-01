//! What a live crocodile does about a player it can reach, on bigmap with truth's shore map: its
//! states by name. Without the install or the map each test passes with a note.

use bevy_ecs::prelude::{Entity, With};
use rsf_net::Packet;

use super::harness::{Harness, packets};
use super::livestock_live::{FRAME, spawn, world_with};
use crate::animal::brain::env::anim_hash;
use crate::combat::damage;
use crate::combat::hit::HitInfo;
use crate::entity::{Networkable, Transform};
use crate::entity::player::Player;
use crate::math::Vec3;
use crate::truth::StringPool;
use crate::vehicle::shore_drift::ShoreMap;
use crate::watch::Field;
use crate::world::WorldInfo;

const CROCODILE: &str = "assets/rust.ai/agents/crocodile/crocodile.prefab";
/// Protects its rider from animals; the deployed chair doesn't.
const SOFA_SEAT: &str = "assets/prefabs/deployable/sofa/seats/sofaseat.prefab";
const CHAIR: &str = "assets/prefabs/deployable/chair/chair.deployed.prefab";
/// Flat ground over 30 m from any shore.
const INLAND: (f32, f32) = (480.0, -210.0);

struct Scene {
    h: Harness,
    croc: Entity,
    player: Entity,
}

/// A crocodile at `at` and an awake player `ahead` m in front of it.
fn scene(at: (f32, f32), ahead: f32) -> Option<Scene> {
    let mut h = world_with(|c| c.ai.croc_live = true)?;
    h.join(1, 7);
    let w = h.sim.world_mut();
    let player = w.query_filtered::<Entity, With<Player>>().single(w).unwrap();
    let p = w.get::<Transform>(player).unwrap().position;
    h.wake(1, p);
    let w = h.sim.world_mut();
    let y = w.resource::<WorldInfo>().height.height(at.0, at.1 + ahead);
    crate::entity::antihack::teleport(w, player, Vec3::new(at.0, y, at.1 + ahead));
    // its network group follows a teleport seconds later
    let group = |h: &Harness| h.sim.world().get::<Networkable>(player).unwrap().group;
    let before = group(&h);
    assert!((0..300).any(|_| {
        h.advance(FRAME);
        group(&h) != before
    }));
    h.advance_updates();
    let croc = spawn(h.sim.world_mut(), CROCODILE, at);
    Some(Scene { h, croc, player })
}

/// A dry spot within 20 m of a shore.
fn beach() -> Option<(f32, f32)> {
    let h = world_with(|_| ())?;
    let w = h.sim.world();
    let (shore, height) = (&w.resource::<ShoreMap>().0, &w.resource::<WorldInfo>().height);
    let layers = w.resource::<crate::world::layers::TerrainLayers>();
    let grid = (-45..45).flat_map(|i| (-45..45).map(move |k| (20.0 * i as f32, 20.0 * k as f32)));
    let flat = |x: f32, z: f32| {
        let y = height.height(x, z);
        let near = [(0.0, 6.0), (4.0, 0.0), (-4.0, 0.0), (0.0, -4.0)];
        near.iter().all(|(dx, dz)| (height.height(x + dx, z + dz) - y).abs() < 0.6 && height.height(x + dx, z + dz) > 1.0 + layers.water_level(x + dx, z + dz))
    };
    let d = |x: f32, z: f32| shore.coarse_distance([x, height.height(x, z), z]);
    Some(grid.filter(|&(x, z)| flat(x, z)).find(|&(x, z)| (-18.0..-8.0).contains(&d(x, z))).expect("a beach"))
}

impl Scene {
    fn state(&self) -> String {
        let w = self.h.sim.world();
        let mut all = crate::probe::inventory::iter::<Field>();
        let v = all.find_map(|f| (f.path == "FSMComponent.CurrentState.Name").then(|| (f.read)(w, self.croc)).flatten());
        format!("{v:?}").split('"').nth(1).unwrap_or("-").to_owned()
    }

    /// The states it goes through in `seconds`, in order.
    fn states(&mut self, seconds: f32) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for _ in 0..(seconds / FRAME.as_secs_f32()) as u32 {
            self.h.advance(FRAME);
            let s = self.state();
            if out.last() != Some(&s) {
                out.push(s);
            }
        }
        out
    }
}

fn has(states: &[String], name: &str) -> bool {
    states.iter().any(|s| s == name)
}

#[test]
fn a_crocodile_turns_back_from_a_player_far_from_water() {
    let Some(mut s) = scene(INLAND, 9.0) else { return };
    let d = s.h.sim.world().resource::<ShoreMap>().0.coarse_distance([INLAND.0, 0.0, INLAND.1]);
    assert!(d < -30.0, "{d} m from the shore");
    let states = s.states(12.0);
    assert!(has(&states, "charge") && has(&states, "Flee"), "{states:?}");
}

#[test]
fn a_crocodile_bites_the_player_it_reaches() {
    let Some(at) = beach() else { return };
    let mut s = scene(at, 6.0).unwrap();
    let health = |s: &Scene| crate::combat::state::health(s.h.sim.world(), s.player);
    let before = health(&s);
    let states = s.states(12.0);
    assert!(["Static attack", "belly flop"].iter().any(|a| has(&states, a)), "{states:?}");
    assert!(health(&s) < before, "no bite landed: {states:?}");
}

#[test]
fn a_crocodile_leaves_a_rider_its_mount_protects() {
    let Some(at) = beach() else { return };
    for (seat, protects) in [(SOFA_SEAT, true), (CHAIR, false)] {
        let mut s = scene(at, 6.0).unwrap();
        let w = s.h.sim.world_mut();
        let e = spawn(w, seat, (at.0, at.1 + 6.0));
        crate::vehicle::npc_mount::attempt_mount_unchecked(w, s.player, e);
        assert!(crate::entity::player_flags::is_mounted(w, s.player));
        let states = s.states(4.0);
        assert!(has(&states, "charge"), "{seat}: {states:?}");
        assert_eq!(has(&states, "Flee"), protects, "{seat}: {states:?}");
    }
}

#[test]
fn a_hit_crocodile_flinches() {
    let Some(mut s) = scene(INLAND, 9.0) else { return };
    s.states(1.0);
    let w = s.h.sim.world_mut();
    let at: rsf_physics::Vec3 = w.get::<Transform>(s.croc).unwrap().position.into();
    let mut hit = HitInfo::new_damage(Some(s.player), s.croc, damage::BULLET, 10.0, at, at - rsf_physics::v3(0.0, 0.0, 2.0));
    hit.point_end = at;
    let rpc = w.resource::<StringPool>().get("CL_PlayAdditiveMontage");
    crate::melee::on_attacked(w, s.croc, &mut hit);
    let sent: Vec<i32> = (0..5)
        .flat_map(|_| packets(&s.h.advance(FRAME), 1))
        .filter_map(|p| match p {
            Packet::RpcMessage(r) if r.name_id == rpc => Some(i32::from_le_bytes(r.args[..4].try_into().unwrap())),
            _ => None,
        })
        .collect();
    assert_eq!(sent, [anim_hash("crocodile_hit")]);
}

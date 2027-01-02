//! The heavy and the shotgun scientist (`Scientist2FSM_Heavy`, `_Shotgun`): each fights its own way.

use bevy_ecs::prelude::*;

use super::metabolism_fixture::give;
use super::npc_sci2_fight::arena;
use super::npc_sci2_rush::AK47;
use super::npc_targets::{Arena, FRAME};
use super::npc_throw::{AT, ground};
use crate::combat::damage::BULLET;
use crate::combat::hit::HitInfo;
use crate::combat::hurt::Combat;
use crate::combat::hurt_call::hurt_info;
use crate::entity::antihack::teleport;
use crate::entity::{NetId, NetIndex, Networkable, Transform};
use crate::guns::magazine::Magazine;
use crate::math::Vec3;
use crate::npc::weapon::NpcWeapon;

const HEAVY: &str = "scientist/gen2/scientist2.heavy.prefab";
const SHOTGUN: &str = "scientist/gen2/scientist2.shotgun.prefab";
const F1: &str = "assets/rust.ai/agents/npcplayer/humannpc/scientist/gen2/scientist2.grenade.f1.deployed.prefab";

fn ammo(w: &World, npc: Entity) -> i32 {
    let gun = w.get::<NpcWeapon>(npc).unwrap().0.held_entity;
    let gun = w.resource::<NetIndex>().0[&NetId(gun)];
    w.get::<Magazine>(gun).unwrap().contents
}

/// A frame of the guard: how far it stands from `seen`, how far it moved, the shots it fired.
#[derive(Debug, Clone, Copy)]
struct Step {
    away: f32,
    moved: f32,
    shots: i32,
}

fn watch(a: &mut Arena, npc: Entity, seen: Vec3, frames: usize) -> Vec<Step> {
    let at = |w: &World| w.get::<Transform>(npc).unwrap().position;
    let mut steps = Vec::new();
    for _ in 0..frames {
        let w = a.h.sim.world();
        let (before, had) = (at(w), ammo(w, npc));
        a.heal_players();
        a.h.advance(FRAME);
        let w = a.h.sim.world();
        let p = at(w);
        let shots = (had - ammo(w, npc)).max(0);
        steps.push(Step { away: (p.x - seen.x).hypot(p.z - seen.z), moved: (p.x - before.x).hypot(p.z - before.z), shots });
    }
    steps
}

/// A guard with an armed player in the open `ahead` of it.
fn face(a: &mut Arena, path: &str, ahead: f32) -> (Entity, Vec3) {
    give(&mut a.h, 1, AK47, 1);
    let npc = a.put(path, 0.0);
    for _ in 0..30 {
        a.h.advance(FRAME);
    }
    let seen = ground(a.h.sim.world(), AT.0, AT.1 + ahead);
    teleport(a.h.sim.world_mut(), a.awake, seen);
    (npc, seen)
}

fn shots(steps: &[Step]) -> i32 {
    steps.iter().map(|s| s.shots).sum()
}

#[test]
#[ignore = "needs out/m2-26139947-2000, out/truth/26139947, out/physics/26139947 and libRustNative.so"]
fn a_heavy_walks_up_shooting_and_stands_within_eight_metres() {
    let a = &mut arena();
    let (npc, seen) = face(a, HEAVY, 20.0);
    let steps = watch(a, npc, seen, 540);
    let walking = steps.iter().filter(|s| s.moved > 0.01 && s.shots > 0).count();
    let fastest = steps.iter().map(|s| s.moved).fold(0.0, f32::max) / FRAME.as_secs_f32();
    let last = &steps[450..];
    println!("heard: {walking} shots on the walk at up to {fastest} m/s, stands {} m away, {} shots there", last[0].away, shots(last));
    assert!(walking > 0, "no shot on the walk");
    assert!(fastest < 1.8, "it walks: {fastest} m/s");
    assert!(last.iter().all(|s| s.moved < 0.001 && (7.5..=8.0).contains(&s.away)), "{:?}", last.last());
    assert!(shots(last) > 0, "no shot standing");
}

/// `useSuppressiveFire`: it shoots on at where the player should be by now.
#[test]
#[ignore = "needs out/m2-26139947-2000, out/truth/26139947, out/physics/26139947 and libRustNative.so"]
fn a_heavy_shoots_on_where_it_lost_the_player() {
    let a = &mut arena();
    let (npc, seen) = face(a, HEAVY, 25.0);
    let before = watch(a, npc, seen, 120);
    teleport(a.h.sim.world_mut(), a.awake, Vec3 { y: seen.y - 3.0, ..seen });
    // a guard knows for a second more where a lost target is
    watch(a, npc, seen, 45);
    let after = watch(a, npc, seen, 150);
    println!("heard: {} shots in view, {} at nobody", shots(&before), shots(&after));
    assert!(shots(&before) > 0 && shots(&after) > 0);
}

#[test]
#[ignore = "needs out/m2-26139947-2000, out/truth/26139947, out/physics/26139947 and libRustNative.so"]
fn a_shotgun_scientist_runs_up_to_an_armed_player() {
    let a = &mut arena();
    let (npc, seen) = face(a, SHOTGUN, 18.0);
    let steps = watch(a, npc, seen, 300);
    let nearest = steps.iter().map(|s| s.away).fold(f32::MAX, f32::min);
    println!("heard: nearest {nearest} m");
    assert!(nearest < 7.5, "{nearest} m");
}

/// Capture gf1's eight hits of 50: five on a bone, which it survives, then three on the backpack, whose third blows up.
#[test]
#[ignore = "needs out/m2-26139947-2000, out/truth/26139947, out/physics/26139947 and libRustNative.so"]
fn a_heavy_dies_with_its_backpack() {
    let a = &mut arena();
    let (npc, _) = face(a, HEAVY, 20.0);
    let w = a.h.sim.world_mut();
    let f1 = w.resource::<crate::truth::Prefabs>().id_of(F1).unwrap();
    let at = w.get::<Transform>(npc).unwrap().position;
    let point = rsf_physics::v3(at.x, at.y + 1.3, at.z - 0.4);
    let mut left = Vec::new();
    for bone in [319_437_478, 319_437_478, 319_437_478, 319_437_478, 319_437_478, 0, 0, 0] {
        let mut info = HitInfo::new_damage(Some(a.awake), npc, BULLET, 50.0, point, point);
        info.hit_bone = bone;
        info.hit_normal_world = rsf_physics::v3(0.0, 0.0, -1.0);
        hurt_info(w, npc, &mut info);
        left.push(w.get::<Combat>(npc).map(|c| (c.health, c.dead)));
    }
    let bombs: Vec<Vec3> = w.query::<(&Networkable, &Transform)>().iter(w).filter(|(n, _)| n.prefab_id == f1).map(|(_, t)| t.position).collect();
    println!("heard: health after each hit {left:?}, explosives {bombs:?}");
    assert!(left[..5].windows(2).all(|p| p[1].unwrap().0 < p[0].unwrap().0), "a hit on a bone hurts: {left:?}");
    assert!(left[5] == left[4] && left[6] == left[4], "the backpack takes its hits: {left:?}");
    assert!(left[7].is_none_or(|c| c.1), "it dies of the third: {left:?}");
    assert_eq!(bombs.len(), 1, "{bombs:?}");
}

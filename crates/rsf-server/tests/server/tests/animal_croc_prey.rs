//! Where a live crocodile goes when it gives up, and what it does with a corpse and with a player on a
//! foundation (scene: animal_croc.rs).

use std::path::{Path, PathBuf};

use bevy_ecs::prelude::{Entity, With, World};
use rsf_physics::{Quat, Vec3 as PVec3, v3};

use super::animal_croc::{CROCODILE, SOFA_SEAT, Scene, beach, has, live, scene, visitor};
use super::livestock_live::{FRAME, spawn, world_from, world_with};
use crate::base::flags::{self, RESERVED3};
use crate::building::defs::grade;
use crate::building::hammer::change_grade_and_skin;
use crate::building::spawn::{Builder, spawn_construction};
use crate::combat::corpse::PlayerCorpse;
use crate::config::ServerConfig;
use crate::entity::bounds::{position, rotation_of};
use crate::world::WorldInfo;
use crate::world::layers::TerrainLayers;

const FOUNDATION: u32 = 72_949_757;

fn depth(w: &World, e: Entity) -> f32 {
    let p = position(w, e).unwrap();
    w.resource::<TerrainLayers>().water_level(p.x, p.z) - w.resource::<WorldInfo>().height.height(p.x, p.z)
}

#[test]
fn a_crocodile_that_gives_up_returns_to_the_water() {
    let Some(at) = beach() else { return };
    let mut s = scene(at, 6.0).unwrap();
    let w = s.h.sim.world_mut();
    let seat = spawn(w, SOFA_SEAT, (at.0, at.1 + 6.0));
    crate::vehicle::npc_mount::attempt_mount_unchecked(w, s.player, seat);
    assert!(depth(w, s.croc) < 0.0, "it starts on land");
    let (mut fled, mut deepest) = (false, 0.0f32);
    for _ in 0..(30.0 / FRAME.as_secs_f32()) as u32 {
        s.h.advance(FRAME);
        match s.state().as_str() {
            "Flee" => fled = true,
            "DiveRoam" => deepest = deepest.max(depth(s.h.sim.world(), s.croc)),
            _ => {}
        }
    }
    assert!(fled && deepest > 0.5, "fled {fled}, {deepest} m deep");
}

/// A player's: an animal corpse's bounds reach 3 m down, into the sea's height on a beach.
#[test]
fn a_crocodile_drags_a_corpse_into_the_water() {
    let Some(at) = beach() else { return };
    let (mut h, player) = visitor(world_with(live).unwrap(), at, 6.0);
    let w = h.sim.world_mut();
    crate::combat::commands::kill(w, player);
    let c = w.query_filtered::<Entity, With<PlayerCorpse>>().single(w).expect("a corpse");
    // food only once it sleeps
    assert!((0..600).any(|_| {
        h.advance(FRAME);
        h.sim.world().get::<crate::item_physics::ItemBody>(c).is_none()
    }));
    let w = h.sim.world_mut();
    let lay = position(w, c).unwrap();
    let croc = spawn(w, CROCODILE, at);
    let mut s = Scene { h, croc, player };
    let (mut states, mut dragged) = (Vec::new(), 0);
    for _ in 0..(60.0 / FRAME.as_secs_f32()) as u32 {
        s.h.advance(FRAME);
        let state = s.state();
        let w = s.h.sim.world();
        let drags = state == "BringFoodBackToWater";
        assert_eq!(flags::has(w, c, RESERVED3), drags, "{state}");
        if drags {
            dragged += 1;
            let p = position(w, s.croc).unwrap();
            let snout = p + rotation_of(w, s.croc).rotate(v3(0.0, 0.6, 1.6));
            let off = (position(w, c).unwrap() - snout).length_squared().sqrt();
            assert!(dragged < 4 || off < 0.8, "the corpse is {off} m from the snout");
        } else if dragged > 0 {
            break;
        }
        if states.last() != Some(&state) {
            states.push(state);
        }
    }
    assert!(has(&states, "approachFood") && dragged > 10, "{dragged} frames, {states:?}");
    let w = s.h.sim.world();
    let moved = (position(w, c).unwrap() - lay).length_squared().sqrt();
    assert!(moved > 4.0 && depth(w, c) > 0.0, "moved {moved} m, {} m deep", depth(w, c));
}

/// Building data and colliders in `content`, as a server loads them.
fn with_building(content: &mut crate::sim::Content) {
    let root = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let map = root.join("out/m2-26139947-2000/proceduralmap.2000.2026.289.map");
    let mut cfg = ServerConfig::new(&map);
    cfg.truth = root.join(crate::config::DEFAULT_TRUTH);
    cfg.building = Some(root.join(crate::config::DEFAULT_BUILDING));
    let colliders = root.join(crate::config::DEFAULT_COLLIDERS);
    (content.building, content.blocks) = crate::building::load::load_quiet(&cfg, &content.truth).unwrap();
    let parsed = crate::physics::parse_map(Path::new(&map)).unwrap();
    content.physics = Some(crate::physics::load(&parsed, Some(&colliders)).unwrap());
}

/// A foundation of `to` grade, its top `up` m over the ground at `at`.
fn foundation(w: &mut World, player: Entity, at: (f32, f32), up: f32, to: i32) -> (Entity, PVec3) {
    let c = w.resource::<crate::building::BuildingDefs>().get(FOUNDATION).unwrap().clone();
    let by = Builder { planner: player, player, userid: 7, item_uid: 0, item_skin: 0, condition: None, instance_data: None };
    let top = v3(at.0, w.resource::<WorldInfo>().height.height(at.0, at.1) + up, at.1);
    let e = spawn_construction(w, &c, top, Quat::IDENTITY, &by, None).unwrap();
    if to != grade::TWIGS {
        change_grade_and_skin(w, e, to, 0);
    }
    (e, top)
}

#[test]
fn a_crocodile_breaks_the_twig_foundation_under_a_player_out_of_reach() {
    let Some(at) = beach() else { return };
    for (to, breaks) in [(grade::TWIGS, true), (grade::STONE, false)] {
        let (mut h, player) = visitor(world_from(live, with_building).unwrap(), at, 7.0);
        let w = h.sim.world_mut();
        let (base, top) = foundation(w, player, (at.0, at.1 + 7.0), 3.0, to);
        // past the edge: the deck hides a player on it from below
        crate::entity::antihack::teleport(w, player, (top - v3(0.0, 0.0, 2.2)).into());
        let croc = spawn(w, CROCODILE, at);
        let mut s = Scene { h, croc, player };
        let states = s.states(20.0);
        assert!(has(&states, "MoveToFoundation") && has(&states, "BreakFoundation"), "grade {to}: {states:?}");
        assert_eq!(s.h.sim.world().get_entity(base).is_err(), breaks, "grade {to}: {states:?}");
    }
}

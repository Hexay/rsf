//! StabilityEntity support values on the harness, from the fixture's foundation/wall/floor
//! sockets. Expected values follow StabilityEntity.SupportValue by hand: a wall's `wall-male`
//! carries 0.7 of what it stands on, a floor edge (`floor-male`) 0.25, a wall's side
//! (`StabilitySocket`) 0.1 of its neighbour's support without this wall; Mono sums wide.

use std::time::Duration;

use bevy_ecs::prelude::Entity;

use super::harness::*;
use crate::config::ServerConfig;
use crate::entity::{NetId, NetIndex, Networkable, Transform, spawn::spawn_prefab};
use crate::math::Vec3;
use crate::net::NetCommand;
use crate::sim::Content;
use crate::stability::fixture::{FLOOR, FOUNDATION, WALL, block_defs, prefab_infos};
use crate::stability::{Links, Stability};
use crate::testing::synthetic_truth;
use crate::truth::Prefabs;

/// `num += value * factor` as Mono evaluates it: wide, narrowed at the store.
pub fn madd(acc: f32, value: f32, factor: f32) -> f32 {
    (acc as f64 + value as f64 * factor as f64) as f32
}

pub fn content() -> Content {
    let mut truth = synthetic_truth();
    let infos: Vec<_> = truth
        .prefabs
        .iter()
        .cloned()
        .chain(prefab_infos())
        .collect();
    truth.prefabs = Prefabs::new(infos);
    Content {
        truth,
        blocks: block_defs(),
        ..Default::default()
    }
}

/// A base under construction at `origin`: every piece is placed as Planner.SpawnConstruction
/// does (spawn → ServerInit → UpdateSurroundingEntities) between two sim steps.
pub struct Base {
    pub h: Harness,
    pub origin: Vec3,
}

impl Base {
    pub fn new() -> Self {
        Self::with(|_| {})
    }

    pub fn with(f: impl FnOnce(&mut ServerConfig)) -> Self {
        Self {
            h: Harness::with_content(f, content()),
            origin: Vec3::new(10.0, 5.0, 10.0),
        }
    }

    /// Player 1 joined (asleep, subscribed); the base 6 m from its spawn.
    pub fn with_player() -> Self {
        let mut b = Self::new();
        b.h.join(1, 7);
        let w = b.h.sim.world();
        let p = w
            .get::<Transform>(w.resource::<NetIndex>().0[&NetId(A_ID)])
            .unwrap()
            .position;
        b.origin = Vec3::new(p.x + 6.0, p.y, p.z);
        b
    }

    pub fn place(&mut self, prefab: u32, at: (f32, f32, f32), yaw: f32) -> Entity {
        let o = self.origin;
        let p = Vec3::new(o.x + at.0, o.y + at.1, o.z + at.2);
        let w = self.h.sim.world_mut();
        let e = spawn_prefab(
            w,
            prefab,
            p,
            Vec3::new(0.0, yaw, 0.0),
            Vec3::new(1.0, 1.0, 1.0),
        )
        .unwrap();
        crate::lifecycle::server_init(w, e);
        crate::stability::update_surrounding_entities(w, e);
        e
    }

    pub fn foundation(&mut self) -> Entity {
        self.place(FOUNDATION, (0.0, 0.0, 0.0), 0.0)
    }

    /// A wall on the foundation's edge 1 (south, z = −1.5), `level` walls up.
    pub fn south(&mut self, level: u32) -> Entity {
        self.place(WALL, (0.0, 3.0 * level as f32, -1.5), 90.0)
    }

    pub fn north(&mut self, level: u32) -> Entity {
        self.place(WALL, (0.0, 3.0 * level as f32, 1.5), 90.0)
    }

    pub fn west(&mut self, level: u32) -> Entity {
        self.place(WALL, (-1.5, 3.0 * level as f32, 0.0), 0.0)
    }

    /// A floor on top of the first level of walls.
    pub fn floor(&mut self) -> Entity {
        self.place(FLOOR, (0.0, 3.0, 0.0), 0.0)
    }

    /// One frame.
    pub fn step(&mut self) -> Vec<NetCommand> {
        self.h.advance(Duration::from_millis(1))
    }

    /// (cachedStability, cachedDistanceFromGround), or `None` once destroyed.
    pub fn stability(&self, e: Entity) -> Option<(f32, i32)> {
        let s = self.h.sim.world().get::<Stability>(e)?;
        Some((s.cached_stability, s.cached_distance_from_ground))
    }

    pub fn alive(&self, e: Entity) -> bool {
        self.h.sim.world().get_entity(e).is_ok()
    }

    pub fn id(&self, e: Entity) -> u64 {
        self.h.sim.world().get::<Networkable>(e).unwrap().id.0
    }

    pub fn kill(&mut self, e: Entity) {
        crate::entity::kill::kill(self.h.sim.world_mut(), e);
    }

    /// How many links of `e` connect to `other`.
    pub fn links_between(&self, e: Entity, other: Entity) -> usize {
        let l = self.h.sim.world().get::<Links>(e).unwrap();
        l.links
            .iter()
            .flat_map(|l| &l.connections)
            .filter(|c| c.0 == other)
            .count()
    }
}

const WALL_ON_FOUNDATION: f32 = 0.7;

/// Links found among those within reach, and a save's through the cells (`stability::near`), are those of a look at
/// every socketed entity, in the same order: 24 rooms side by side across the cells' edges and both signs.
#[test]
fn near_links_are_the_full_searchs() {
    let mut b = Base::new();
    for n in 0..24 {
        b.origin = Vec3::new(-20.0 + 3.0 * (n % 12) as f32, 5.0, -5.0 + 3.0 * (n / 12) as f32);
        b.foundation();
        b.south(0);
        b.west(0);
        b.floor();
    }
    let w = b.h.sim.world_mut();
    let links = |w: &mut bevy_ecs::world::World| {
        let mut all: Vec<_> = w.query::<(Entity, &Networkable, &Links)>().iter(w).map(|(e, n, l)| (n.id.0, e, l.links.clone())).collect();
        all.sort_unstable_by_key(|l| l.0);
        all
    };
    let refresh = |w: &mut bevy_ecs::world::World| {
        for (_, e, _) in links(w) {
            crate::stability::refresh_entity_links(w, e, None);
        }
        links(w)
    };
    let within_reach = refresh(w);
    let reaches: Vec<f32> = w.query::<&mut Links>().iter_mut(w).map(|mut l| std::mem::replace(&mut l.reach, f32::INFINITY)).collect();
    assert!(reaches.iter().all(|&r| r > 0.0 && r < 10.0), "{reaches:?}");
    let full = refresh(w);
    assert_eq!(within_reach, full);
    assert!(full.iter().flat_map(|l| &l.2).map(|l| l.connections.len()).sum::<usize>() > 200);
    crate::stability::init_restored(w, None);
    assert_eq!(links(w), full);
}

#[test]
fn a_foundation_is_grounded_full_stability_distance_one() {
    let mut b = Base::new();
    let f = b.foundation();
    assert_eq!(
        b.stability(f),
        Some((0.0, i32::MAX)),
        "ResetState until the first check"
    );
    b.step();
    assert_eq!(b.stability(f), Some((1.0, 1)));
}

#[test]
fn a_wall_on_a_foundation_links_its_male_socket_and_takes_seventy_percent() {
    let mut b = Base::new();
    let f = b.foundation();
    b.step();
    let w = b.south(0);
    b.step();
    assert_eq!(b.links_between(w, f), 1);
    assert_eq!(b.links_between(f, w), 1);
    assert_eq!(b.stability(w), Some((madd(0.0, 1.0, 0.7), 2)));
    assert_eq!(b.stability(w).unwrap().0, WALL_ON_FOUNDATION);
}

#[test]
fn stacked_walls_multiply_by_seventy_percent_and_the_ninth_collapses() {
    let mut b = Base::new();
    b.foundation();
    b.step();
    let mut expect = 1.0f32;
    let mut walls = Vec::new();
    for level in 0..8 {
        let w = b.south(level);
        b.step();
        expect = madd(0.0, expect, 0.7);
        assert_eq!(
            b.stability(w),
            Some((expect, level as i32 + 2)),
            "level {level}"
        );
        walls.push(w);
    }
    assert!((b.stability(walls[1]).unwrap().0 - 0.49).abs() < 1e-6);
    assert!((b.stability(walls[2]).unwrap().0 - 0.343).abs() < 1e-6);
    assert!(
        expect >= 0.05 && madd(0.0, expect, 0.7) < 0.05,
        "0.7^8 holds, 0.7^9 does not"
    );
    let ninth = b.south(8);
    b.step();
    assert!(
        !b.alive(ninth),
        "below stability.collapse: struck out within its first cycle"
    );
    assert!(walls.iter().all(|&w| b.alive(w)));
}

#[test]
fn a_floor_on_two_opposite_walls_takes_a_quarter_of_each() {
    let mut b = Base::new();
    b.foundation();
    let s = b.south(0);
    let n = b.north(0);
    b.step();
    let fl = b.floor();
    b.step();
    assert_eq!(b.links_between(fl, s), 1);
    assert_eq!(b.links_between(fl, n), 1);
    let w = madd(0.0, 1.0, 0.7);
    assert_eq!(
        b.stability(fl),
        Some((madd(madd(0.0, w, 0.25), w, 0.25), 3))
    );
    assert!((b.stability(fl).unwrap().0 - 0.35).abs() < 1e-6);
}

#[test]
fn walls_meeting_at_a_corner_lend_each_other_a_tenth() {
    let mut b = Base::new();
    b.foundation();
    let s = b.south(0);
    b.step();
    assert_eq!(b.stability(s).unwrap().0, WALL_ON_FOUNDATION);
    let w = b.west(0);
    b.step();
    assert_eq!(
        b.links_between(s, w),
        1,
        "one StabilitySocket pair at the shared corner"
    );
    // Each: its foundation's 0.7 plus 0.1 × the other's support without it (0.7).
    let both = madd(madd(0.0, 1.0, 0.7), WALL_ON_FOUNDATION, 0.1);
    assert_eq!(b.stability(s), Some((both, 2)));
    assert_eq!(b.stability(w), Some((both, 2)));
    assert!((both - 0.77).abs() < 1e-6);
}

#[test]
fn a_wall_with_nothing_under_it_collapses_in_its_first_cycle() {
    let mut b = Base::new();
    b.foundation();
    let s = b.south(0);
    b.step();
    // Above the foundation's empty west edge: no male link has a partner.
    let floating = b.west(1);
    b.step();
    assert!(!b.alive(floating));
    assert!(b.alive(s));
}

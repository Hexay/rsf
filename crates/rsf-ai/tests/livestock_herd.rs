//! LivestockAnimal herd queries and footprints: cases from the decompile.

use rsf_ai::livestock::footprint::{Footprint, clearance_of};
use rsf_ai::livestock::herd::{HerdEnv, Mate};
use rsf_ai::livestock::overgrazing::{GrazeConvars, GrazeEnv, GrazedCells, get_cell};
use rsf_ai::livestock::{AgeStage, Convars, Livestock, LivestockEnv, Need};
use rsf_ai::math::V3;

#[derive(Default)]
struct Env {
    t: f32,
    flags: u32,
    mates: Vec<Mate>,
}

impl LivestockEnv for Env {
    fn time(&self) -> f32 {
        self.t
    }
    fn has_flag(&self, f: u32) -> bool {
        self.flags & f != 0
    }
    fn set_flag_networked(&mut self, f: u32, v: bool) {
        if v { self.flags |= f } else { self.flags &= !f }
    }
    fn is_night(&self) -> bool {
        false
    }
    fn entity_exists(&mut self, _id: u64) -> bool {
        true
    }
    fn entity_position(&mut self, _id: u64) -> Option<V3> {
        None
    }
    fn is_destroyed(&mut self, _id: u64) -> bool {
        false
    }
    fn is_dead(&mut self, _id: u64) -> bool {
        false
    }
    fn own_is_dead(&mut self) -> bool {
        false
    }
    fn own_position(&mut self) -> V3 {
        [0.0; 3]
    }
    fn player_dead_sleeping_or_destroyed(&mut self, _id: u64) -> bool {
        false
    }
    fn own_id(&self) -> u64 {
        1
    }
}

impl HerdEnv for Env {
    fn own_prefab_id(&self) -> u32 {
        9
    }
    fn brains_in_sphere(&mut self, _c: V3, _r: f32) -> Vec<Mate> {
        self.mates.clone()
    }
    fn mate(&mut self, id: u64) -> Option<Mate> {
        self.mates.iter().find(|m| m.id == id).copied()
    }
    fn once_perceived_animals(&mut self) -> Option<Vec<(Mate, Option<V3>)>> {
        None
    }
    fn fsm_wants_to_be_alone(&mut self) -> bool {
        false
    }
}

fn mate(id: u64, x: f32) -> Mate {
    Mate {
        id,
        position: [x, 0.0, 0.0],
        destroyed: false,
        dead: false,
        species: Some(1),
        prefab_id: 9,
        age: AgeStage::Infant,
        is_male: false,
        mother: Some(1),
        leading: false,
        wants_to_be_alone: false,
        adult_equivalent: 0.5,
    }
}

#[test]
fn dependents_and_herd_mates() {
    let cow = Livestock { species: Some(1), needs: vec![1.0; 3], ..Default::default() };
    let mut other = mate(3, 2.0);
    other.mother = Some(42);
    let mut e = Env { mates: vec![mate(1, 0.0), mate(2, 5.0), other, Mate { species: Some(2), ..mate(4, 1.0) }], ..Default::default() };
    // Self and other species are not herd mates; only her own calf is her dependent.
    assert_eq!(cow.find_nearest_herd_mate(&mut e, 20.0).map(|m| m.id), Some(3));
    assert_eq!(cow.find_nearest_dependent(&mut e, 20.0).map(|m| m.id), Some(2));
    let (ok, c) = cow.try_get_herd_centroid(&mut e);
    assert!(ok);
    assert_eq!(c, [7.0 / 3.0, 0.0, 0.0]);
}

#[test]
fn count_remembers_nearest_dependent_and_packs() {
    let mut cow = Livestock { species: Some(1), needs: vec![1.0; 3], ..Default::default() };
    let mut e = Env { mates: vec![mate(2, 5.0), mate(3, 1.0)], ..Default::default() };
    assert_eq!(cow.count_herd_mates(&mut e, &Convars::default()), 2);
    assert_eq!(cow.herd.last_shielded, Some(3));
    // Only the calf at 1 m is inside PackingRadius 2.5.
    assert_eq!(cow.count_packing_neighbours(&mut e), 0.5);
    cow.tick_personal_space(&mut e, &Convars::default(), 5.0);
    assert_eq!(cow.need(Need::PersonalSpace), 1.0);
}

#[derive(Default)]
struct Grass {
    t: f32,
    spawned: Vec<V3>,
}

impl GrazeEnv for Grass {
    fn time(&self) -> f32 {
        self.t
    }
    fn overgrazed_area_at(&mut self, _p: V3, _r: f32) -> bool {
        false
    }
    fn spawn_overgrazed_area(&mut self, p: V3) -> bool {
        self.spawned.push(p);
        true
    }
    fn log(&mut self, _m: &str) {}
}

#[test]
fn second_graze_overgrazes_unless_recovered() {
    let cv = GrazeConvars::default();
    let mut cells = GrazedCells::default();
    let mut g = Grass::default();
    assert_eq!(get_cell(&cv, [-0.5, 0.0, 12.0]), (-1, 2));
    cells.register_graze(&mut g, &cv, [1.0, 0.0, 1.0]);
    // A full cooldown later the tally restarts at one.
    g.t = 1800.0;
    cells.register_graze(&mut g, &cv, [1.0, 0.0, 1.0]);
    assert!(g.spawned.is_empty());
    g.t = 1801.0;
    cells.register_graze(&mut g, &cv, [2.0, 0.0, 2.0]);
    assert_eq!(g.spawned, vec![[2.0, 0.0, 2.0]]);
    assert!(cells.0.is_empty());
}

impl rsf_ai::livestock::sync::SyncQueue for Env {
    fn queue_sync_var(&mut self, id: u8) {
        self.flags |= u32::from(id) << 24;
    }
}

#[test]
fn milk_and_shear_ready_flags() {
    use rsf_ai::livestock::produce::{Fleece, PRODUCE_READY, cow_server_init};
    let mut e = Env::default();
    cow_server_init(&Livestock { is_male: true, ..Default::default() }, &mut e);
    assert_eq!(e.flags & PRODUCE_READY, 0);
    cow_server_init(&Livestock::default(), &mut e);
    assert_ne!(e.flags & PRODUCE_READY, 0);
    let mut f = Fleece { shorn_quadrants: 15 };
    f.server_init(&mut e);
    assert_eq!(e.flags & PRODUCE_READY, 0);
    f.enable_shearing(&mut e);
    assert_eq!(e.flags, PRODUCE_READY | 7 << 24);
}

#[test]
fn footprints_overlap() {
    let a = Footprint::of_at([0.0; 3], [0.5, 1.0, 1.0], [0.0; 3], [0.0, 0.0, 1.0]);
    let b = Footprint::of_at([0.0; 3], [0.5, 1.0, 1.0], [0.75, 0.0, 0.0], [0.0, 0.0, 1.0]);
    assert_eq!(Footprint::penetration(&a, &b), 0.25);
    assert_eq!(clearance_of(&[b], &a), -0.25);
}

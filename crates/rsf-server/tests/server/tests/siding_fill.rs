//! The rail population on made-up sidings: who goes where, in which order the draws come.

use std::cell::RefCell;

use super::spawn::{def, layers, world};
use crate::math::Vec3;
use crate::spawn::population::Population;
use crate::spawn::prefabs::PrefabEntry;
use crate::spawn::siding_pop::{Car, Siding, get_spawn_pos_override};
use crate::spawn::{HandlerSettings, PopulationDef, SpawnContext, SpawnConvars, SpawnRng, SpawnWorld};
use crate::world::layers::TerrainLayers;

const WAGON: Car = Car { engine: false, radius: 9.0 };
const ENGINE: Car = Car { engine: true, radius: 9.0 };

/// Sidings along z, 1000 m apart in x; `cars` are the spheres' obstacles.
struct Yard {
    layers: TerrainLayers,
    sidings: RefCell<Vec<Siding>>,
    cars: RefCell<Vec<Vec3>>,
}

impl SpawnWorld for Yard {
    fn layers(&self) -> &TerrainLayers {
        &self.layers
    }
    fn height(&self, _: f32, _: f32) -> f32 {
        0.0
    }
    fn normal(&self, _: f32, _: f32) -> Vec3 {
        Vec3::new(0.0, 1.0, 0.0)
    }
    fn slope01(&self, _: f32, _: f32) -> f32 {
        0.0
    }
    fn placement_cast(&self, _: Vec3, _: f32, _: f32, _: u32) -> Option<(f32, u8)> {
        None
    }
    fn check_sphere(&self, _: Vec3, _: f32, _: u32) -> bool {
        false
    }
    fn sidings(&self) -> Vec<Siding> {
        self.sidings.borrow().clone()
    }
    fn siding_point(&self, siding: usize, distance: f32) -> (Vec3, Vec3) {
        (Vec3::new(siding as f32 * 1000.0, 1.0, distance), Vec3::new(0.0, 0.0, 1.0))
    }
    fn vehicle_in_sphere(&self, p: Vec3, radius: f32) -> bool {
        self.cars.borrow().iter().any(|c| c.x == p.x && (c.z - p.z).abs() < radius)
    }
}

/// Plays the given fractions of each range and keeps the ranges asked for.
struct Script {
    at: Vec<f32>,
    asked: Vec<(f32, f32)>,
}

impl SpawnRng for Script {
    fn value(&mut self) -> f32 {
        self.range_f(0.0, 1.0)
    }
    fn range_f(&mut self, min: f32, max: f32) -> f32 {
        let t = self.at.get(self.asked.len()).copied().unwrap_or(0.5);
        self.asked.push((min, max));
        min + t * (max - min)
    }
    fn range_i(&mut self, min: i32, max: i32) -> i32 {
        (self.range_f(min as f32, max as f32) as i32).min(max - 1).max(min)
    }
}

fn yard(sidings: &[(f32, bool)]) -> Yard {
    let sidings = sidings.iter().map(|&(length, has_engine)| Siding { length, has_engine }).collect();
    Yard { layers: layers(8, |_, _| 0), sidings: RefCell::new(sidings), cars: RefCell::default() }
}

fn script(at: &[f32]) -> Script {
    Script { at: at.to_vec(), asked: Vec::new() }
}

fn place(y: &Yard, rng: &mut Script, car: Option<Car>) -> Option<Vec3> {
    let (handler, convars) = (HandlerSettings::default(), SpawnConvars::default());
    get_spawn_pos_override(&mut SpawnContext { world: y, rng, handler: &handler, convars: &convars, players: 0 }, car).map(|p| p.0)
}

#[test]
fn an_engine_takes_the_first_siding_without_one() {
    let y = yard(&[(200.0, true), (250.0, false), (300.0, false)]);
    let mut rng = script(&[0.5]);
    assert_eq!(place(&y, &mut rng, Some(ENGINE)), Some(Vec3::new(1000.0, 1.5, 125.0)));
    assert_eq!(rng.asked, [(75.0, 175.0)]);
    let mut rng = script(&[0.9, 0.0]);
    assert_eq!(place(&y, &mut rng, Some(WAGON)), Some(Vec3::new(2000.0, 1.5, 75.0)));
    assert_eq!(rng.asked, [(0.0, 3.0), (75.0, 225.0)]);
    assert_eq!(place(&y, &mut script(&[]), None), None);
    assert_eq!(place(&yard(&[]), &mut script(&[]), Some(ENGINE)), None);
}

#[test]
fn a_short_siding_draws_no_point_and_a_full_one_ends_after_twenty() {
    let mut rng = script(&[]);
    assert_eq!(place(&yard(&[(79.0, false)]), &mut rng, Some(WAGON)), None);
    assert_eq!(rng.asked, vec![(0.0, 1.0); 20]);
    let y = yard(&[(160.0, false)]);
    y.cars.borrow_mut().push(Vec3::new(0.0, 1.5, 80.0));
    let mut rng = script(&[]);
    assert_eq!(place(&y, &mut rng, Some(ENGINE)), None);
    assert_eq!(rng.asked, vec![(75.0, 85.0); 20]);
}

#[test]
fn every_siding_gets_an_engine_after_the_fill() {
    let y = yard(&[(200.0, false), (300.0, true), (400.0, false)]);
    let w = world(layers(8, |_, _| 0));
    let d = PopulationDef { type_name: "ConvarControlledSpawnPopulationRail".into(), ..def(1.0) };
    let prefab = |id: u32| PrefabEntry { id, path: format!("p{id}"), weight: 1.0, weight_scale: None };
    let mut pop = Population::new(0, d, vec![prefab(100), prefab(101), prefab(102)], &w.layers);
    pop.cars = vec![Some(ENGINE), Some(ENGINE), Some(WAGON)];
    let (handler, convars) = (HandlerSettings::default(), SpawnConvars::default());
    let mut rng = script(&[0.6, 0.0, 0.0, 1.0]);
    let mut ctx = SpawnContext { world: &y, rng: &mut rng, handler: &handler, convars: &convars, players: 0 };
    let made = pop.rail_sub_fill(&mut ctx, 0,true, &mut |_| true);
    let made: Vec<_> = made.iter().map(|d| (d.prefab_id, d.position.x, d.position.z)).collect();
    assert_eq!(made, [(101, 0.0, 75.0), (100, 2000.0, 325.0)]);
    assert_eq!(rng.asked, [(0.0, 2.0), (75.0, 125.0), (0.0, 2.0), (75.0, 325.0)]);
    assert_eq!(pop.distribution.count, 2);
}

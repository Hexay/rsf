use std::sync::Arc;

use bevy_ecs::prelude::*;
use rsf_antihack::speed::{max_speed, rdc};
use rsf_antihack::{AntiHackState, Config, MoveContext};
use rsf_physics::{Collider, Geom, Obb, Quat, v3};
use rsf_server::entity::Transform;
use rsf_server::entity::antihack::AntiHack;
use rsf_server::entity::antihack_speed::{CachedAt, refresh, with_player_terms};
use rsf_server::entity::colliders::PlayerShape;
use rsf_server::entity::player_move::MoveScales;
use rsf_server::math::Vec3;
use rsf_server::physics::Physics;
use rsf_server::world::layers::{BIOME_PLANES, BiomeMap, SPLAT_PLANES, SplatMap, TerrainLayers, TopologyMap};
use rsf_server::world::{HeightMap, WorldInfo, player_water};

fn player(w: &mut World, y: f32, reduction: f32, bonus: f32) -> Entity {
    let scales = MoveScales { clothing_move_speed_reduction: reduction, clothing_water_speed_bonus: bonus, ..Default::default() };
    let state = AntiHackState::new(v3(0.0, y, 0.0));
    w.spawn((Transform { position: Vec3::new(0.0, y, 0.0), ..Default::default() }, scales, AntiHack { state, model_flags: 0, cached: CachedAt::default() })).id()
}

fn budget(w: &World, e: Entity, cached: CachedAt) -> f32 {
    let cfg = Config::default();
    let ctx = with_player_terms(w, e, cfg.speedhack_water_threshold, cached, MoveContext::default());
    max_speed(&cfg, &ctx, rdc(&cfg, &ctx))
}

fn dry(reduction: f32, drag: f32) -> f32 {
    let mut w = World::new();
    let e = player(&mut w, 50.0, reduction, 0.0);
    budget(&w, e, CachedAt { drag, water_factor: Some(0.0), ..Default::default() })
}

/// CalcSpeedHackSpeedJob on dry land: `Lerp(2.8 × (1 − clothing), 0, max(drag, clothing))`.
#[test]
fn drag_and_clothing_cut_the_budget() {
    assert_eq!(dry(0.0, 0.0), 2.8);
    assert!((dry(0.0, 0.5) - 1.4).abs() < 1e-6, "barbed wire");
    assert!((dry(0.25, 0.0) - 2.8 * 0.75 * 0.75).abs() < 1e-6, "heavy clothes");
    assert!((dry(0.25, 0.5) - 2.8 * 0.75 * 0.5).abs() < 1e-6, "the stronger of the two");
}

/// A sea whose waves ours doesn't know (the deep sea's).
#[test]
fn the_dry_formula_stays_off_unknown_water() {
    let mut w = World::new();
    let e = player(&mut w, -1.5, 0.25, 0.0);
    assert_eq!(budget(&w, e, CachedAt { drag: 0.5, ..Default::default() }), 2.8);
}

const BED: f32 = 5.0;
const RIVER: f32 = 10.0;

fn flat(y: f32) -> HeightMap {
    let v = ((y + 500.0) / 1000.0 * 32767.0).round() as i16;
    HeightMap::new(1000, 2, vec![v; 4]).unwrap()
}

/// A lake above the sea, no ocean topology; `lab`: a WaterVisibilityTrigger around the origin.
fn lake(lab: bool) -> World {
    let mut w = World::new();
    w.insert_resource(TerrainLayers {
        size: 1000.0,
        topology: TopologyMap::new(2, vec![0; 4]).unwrap(),
        biome: BiomeMap::new(2, vec![0; 4 * BIOME_PLANES]).unwrap(),
        splat: SplatMap::new(2, vec![0; 4 * SPLAT_PLANES]).unwrap(),
        water: Some(flat(RIVER)),
    });
    w.insert_resource(WorldInfo { size: 1000, seed: 1, checksum: String::new(), prefabs: vec![], paths: vec![], height: flat(BED), valid_bounds: None });
    w.insert_resource(rsf_server::truth::bones::Bones::default());
    let mut phys = Physics::empty();
    if lab {
        let geom = Geom::Box(Obb { center: v3(0.0, RIVER, 0.0), rotation: Quat::IDENTITY, half: v3(5.0, 5.0, 5.0) });
        let volume = Collider { geom, layer: rsf_physics::layers::layer::TRIGGER, px: None, owner: 0 };
        Arc::get_mut(&mut phys.world).unwrap().set_water_ignores(vec![volume]);
    }
    w.insert_resource(phys);
    w
}

/// The player `depth` under the lake's surface at its feet.
fn wade(w: &mut World, e: Entity, depth: f32) -> CachedAt {
    refresh(w, e, v3(0.0, RIVER - depth, 0.0))
}

#[test]
fn a_lake_covers_the_collider_by_depth() {
    let mut w = lake(false);
    let e = player(&mut w, 0.0, 0.0, 0.0);
    let factor = |w: &mut World, shape: PlayerShape, depth: f32| {
        w.entity_mut(e).insert(shape);
        player_water::factor(w, e, v3(0.0, RIVER - depth, 0.0)).unwrap()
    };
    assert_eq!(factor(&mut w, PlayerShape::Standing, -0.1), 0.0);
    assert!((factor(&mut w, PlayerShape::Standing, 0.9) - 0.5).abs() < 0.02);
    assert!((factor(&mut w, PlayerShape::Ducked, 0.75) - 0.5).abs() < 0.02);
    assert_eq!(factor(&mut w, PlayerShape::Standing, 3.0), 1.0);
}

/// In at 1.17 m of water, out below 0.9 m.
#[test]
fn swimming_holds_until_the_water_is_shallower() {
    let mut w = lake(false);
    let e = player(&mut w, 0.0, 0.0, 0.0);
    let swims: Vec<bool> = [1.05, 1.3, 1.05, 0.8, 1.05].map(|d| wade(&mut w, e, d).swimming).into();
    assert_eq!(swims, [false, true, true, false, false]);
}

/// A clothed swimmer keeps vanilla's swimming budget, `1.7 × (1 − clothing + bonus)`; drag and the
/// second clothing factor are the dry formula's.
#[test]
fn a_clothed_swimmer_in_a_lake_gets_the_swimming_budget() {
    let mut w = lake(false);
    let e = player(&mut w, 0.0, 0.5, 0.2);
    let mut cached = wade(&mut w, e, 1.5);
    cached.drag = 0.5;
    assert!((budget(&w, e, cached) - 1.7 * 0.7).abs() < 1e-6);
}

#[test]
fn a_lab_under_water_is_dry() {
    let mut w = lake(true);
    let e = player(&mut w, 0.0, 0.0, 0.0);
    let inside = wade(&mut w, e, 3.0);
    assert_eq!((inside.water_factor, inside.swimming), (Some(0.0), false));
}

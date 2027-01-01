//! `BaseEntity.WaterFactor` of non-players on bigmap's water, against vanilla's
//! `InverseLerp(bounds.min.y, bounds.max.y, water level)` worked out by hand from the prefabs' bounds.
//! Without the install or the map the test passes with a note.

use bevy_ecs::prelude::World;

use super::livestock_live::{spawn, world_with};
use crate::entity::Transform;
use crate::vehicle::shore_drift::water_factor;
use crate::world::layers::TerrainLayers;

const ROWBOAT: &str = "assets/content/vehicles/boats/rowboat/rowboat.prefab";
const SMOKE: &str = "assets/prefabs/tools/smoke grenade/grenade.smoke.deployed.prefab";
const BOAR_CORPSE: &str = "assets/rust.ai/agents/boar/boar.corpse.prefab";
/// The pond, bigmap's only water above the sea (it has no river), and its level.
const POND: (f32, f32) = (-92.0, -552.0);
const POND_LEVEL: f32 = 7.080_495_4;
const SEA: (f32, f32) = (-560.0, 292.0);

fn factor(w: &mut World, path: &str, at: (f32, f32), y: f32) -> f32 {
    let e = spawn(w, path, at);
    w.get_mut::<Transform>(e).unwrap().position.y = y;
    water_factor(w, e)
}

#[test]
fn water_factor_counts_inland_water_and_the_sea() {
    let Some(mut h) = world_with(|_| ()) else { return };
    let w = h.sim.world_mut();
    let level = |w: &World, at: (f32, f32)| w.resource::<TerrainLayers>().water_level(at.0, at.1);
    assert_eq!((level(w, POND), level(w, SEA)), (POND_LEVEL, 0.0));
    let near = |got: f32, want: f32, what: &str| assert!((got - want).abs() < 1e-4, "{what}: {got}, vanilla {want}");

    // bounds: y -0.25 to 1.75
    near(factor(w, ROWBOAT, POND, POND_LEVEL - 0.25), 0.25, "rowboat in the pond");
    near(factor(w, ROWBOAT, POND, POND_LEVEL + 0.5), 0.0, "rowboat over the pond");
    near(factor(w, ROWBOAT, SEA, -0.25), 0.25, "rowboat in the sea");
    // bounds: y -0.0381 to 0.1825
    near(factor(w, SMOKE, POND, POND_LEVEL - 0.072_195_34), 0.5, "smoke grenade in the pond");
    near(factor(w, SMOKE, POND, POND_LEVEL - 1.0), 1.0, "smoke grenade under the pond");
    // bounds: y -3 to 3
    near(factor(w, BOAR_CORPSE, POND, POND_LEVEL), 0.5, "corpse in the pond");
    near(factor(w, BOAR_CORPSE, SEA, -1.5), 0.75, "corpse in the sea");
    near(factor(w, BOAR_CORPSE, SEA, 2.1), 0.15, "corpse just over the sea");
    near(factor(w, BOAR_CORPSE, SEA, 3.1), 0.0, "corpse high over the sea");
}

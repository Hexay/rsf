//! Spawn populations on vanilla's 1000/12345 map with its truth dump (out/, never tracked):
//! `cargo test -p rsf-server spawn_vanilla -- --ignored --nocapture`.

use std::path::Path;

use crate::math::Vec3;
use crate::spawn::{
    HandlerSettings, SpawnContext, SpawnConvars, SpawnHandler, SpawnWorld, XorshiftRng,
};
use crate::truth::spawns::SpawnPopulations;
use crate::world::HeightMap;
use crate::world::layers::TerrainLayers;

const OUT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../out");

struct MapWorld {
    layers: TerrainLayers,
    height: HeightMap,
}

impl SpawnWorld for MapWorld {
    fn layers(&self) -> &TerrainLayers {
        &self.layers
    }
    fn height(&self, x: f32, z: f32) -> f32 {
        self.height.height(x, z)
    }
    fn normal(&self, x: f32, z: f32) -> Vec3 {
        let d = 1.0;
        let dx = self.height(x + d, z) - self.height(x - d, z);
        let dz = self.height(x, z + d) - self.height(x, z - d);
        let n = Vec3::new(-dx, 2.0 * d, -dz);
        let m = (n.x * n.x + n.y * n.y + n.z * n.z).sqrt();
        Vec3::new(n.x / m, n.y / m, n.z / m)
    }
    fn slope01(&self, x: f32, z: f32) -> f32 {
        self.normal(x, z).y.acos().to_degrees() / 90.0
    }
    fn placement_cast(&self, _: Vec3, _: f32, _: f32, _: u32) -> Option<(f32, u8)> {
        None
    }
    fn check_sphere(&self, _: Vec3, _: f32, _: u32) -> bool {
        false
    }
}

fn prefab_list(json: &str) -> Vec<(u32, String)> {
    let v: Vec<serde_json::Value> = serde_json::from_str(json).unwrap();
    v.iter()
        .filter_map(|e| {
            Some((
                e.get("prefabID")?.as_u64()? as u32,
                e.get("path")?.as_str()?.to_owned(),
            ))
        })
        .collect()
}

#[test]
#[ignore = "needs out/m2 map and out/truth/25675327"]
fn spawn_vanilla_target_counts() {
    let out = Path::new(OUT);
    let bytes = std::fs::read(out.join("m2/proceduralmap.1000.12345.289.map")).unwrap();
    let map = rustmap_format::parse(&bytes).unwrap();
    let world = MapWorld {
        layers: TerrainLayers::from_map(&map).unwrap(),
        height: HeightMap::from_layer(map.world.size, map.layer("height").unwrap()).unwrap(),
    };
    let truth = out.join("truth/25675327");
    let spawns =
        SpawnPopulations::from_json(&std::fs::read_to_string(truth.join("spawns.json")).unwrap())
            .unwrap();
    let known = prefab_list(&std::fs::read_to_string(truth.join("entities.json")).unwrap());
    let mut handler = SpawnHandler::new(
        spawns.handler.clone(),
        spawns.populations.clone(),
        &known,
        &world.layers,
    );
    let convars = SpawnConvars::default();
    let settings: HandlerSettings = handler.settings.clone();
    let mut rng = XorshiftRng(12345);
    let mut ctx = SpawnContext {
        world: &world,
        rng: &mut rng,
        handler: &settings,
        convars: &convars,
        players: 0,
    };
    println!(
        "{:<45} {:>8} {:>7} {:>7} {:>7}",
        "population", "density", "prefabs", "target", "placed"
    );
    let mut total = 0;
    for p in &mut handler.populations {
        let target = p.target_count(world.layers.size, &convars, 0);
        let placed = p.spawn_initial(&mut ctx, &mut |_| true).len();
        total += placed;
        println!(
            "{:<45} {:>8.4} {:>7} {:>7} {:>7}",
            p.def.name,
            p.distribution.density,
            p.prefabs.len(),
            target,
            placed
        );
        if p.def.name == "loot" {
            assert_eq!(target, 25);
        }
    }
    println!("total placed (no Validate): {total}");
    assert!(
        handler
            .populations
            .iter()
            .all(|p| !p.prefabs.is_empty() || p.def.name.contains("railside"))
    );
}

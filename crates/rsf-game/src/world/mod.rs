//! A `.map` world: terrain (`crate::terrain`), the map's placed prefabs streamed by distance
//! (`prefabs`), placeholder water and path ribbons (`water`), and the camera placement and
//! numeric placement check that use the terrain.

pub mod placement;
pub mod prefabs;
pub mod water;

use crate::assets::AssetDb;
use crate::convert;
use crate::terrain::heights::Heights;
use crate::terrain::lod::TerrainPatches;
use crate::terrain::{TerrainPlugin, WorldMap};
use crate::view::View;
use bevy::prelude::*;
use prefabs::{WorldPrefabs, stream_world_prefabs};
use std::sync::{Arc, Mutex};

/// Eye height above the ground for `--eye x,z`.
const GROUND_EYE: f32 = 1.8;

pub struct WorldOptions {
    pub map: Arc<rustmap_format::Map>,
    pub map_path: Option<String>,
    /// Map prefabs load within this many metres of the camera; None: no map prefabs.
    pub prefab_radius: Option<f32>,
    /// Grass fades out by this distance (`crate::grass`); None: no grass.
    pub grass_distance: Option<f32>,
}

pub struct WorldPlugin {
    opts: Mutex<Option<WorldOptions>>,
    heights: Arc<Heights>,
}

impl WorldPlugin {
    /// Decodes the rendered height layer ("terrain", the client's TerrainData; "height" when
    /// absent).
    pub fn new(opts: WorldOptions) -> Result<Self, String> {
        let map = &opts.map;
        let heights = ["terrain", "height"]
            .iter()
            .find_map(|n| Heights::from_layer(map.world.size, map.layer(n)?))
            .ok_or("map has no square terrain/height layer")?;
        Ok(Self {
            heights: Arc::new(heights),
            opts: Mutex::new(Some(opts)),
        })
    }
}

impl Plugin for WorldPlugin {
    fn build(&self, app: &mut App) {
        let Some(opts) = self.opts.lock().ok().and_then(|mut o| o.take()) else {
            return;
        };
        let world = WorldMap {
            map: opts.map.clone(),
            heights: self.heights.clone(),
            path: opts.map_path.clone(),
        };
        app.add_plugins((TerrainPlugin, crate::water::WaterPlugin))
            .insert_resource(world)
            .add_systems(Startup, spawn_water_and_paths)
            .add_systems(Update, place_camera_on_map);
        if let Some(distance) = opts.grass_distance {
            app.add_plugins(crate::grass::GrassPlugin { distance });
        }
        if let Some(radius) = opts.prefab_radius {
            let db = *app.world().resource::<AssetDb>();
            let prefabs = WorldPrefabs::resolve(&opts.map, &db, radius);
            info!("{}", prefabs.summary());
            println!("{}", prefabs.summary());
            // After the spawner: a root despawned while its parts spawn in the same frame must take
            // them with it; the other order leaves the parts as orphans at their local transforms.
            app.insert_resource(prefabs)
                .add_systems(Update, stream_world_prefabs.after(crate::spawn::spawn_pending_prefabs));
        }
    }
}

fn spawn_water_and_paths(
    mut commands: Commands,
    world: Res<WorldMap>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let (rivers, roads) = water::spawn_water_and_paths(
        &mut commands,
        &mut meshes,
        &mut materials,
        &world.map,
        &world.heights,
    );
    info!(
        "map {} m: {} paths ({rivers} rivers, {roads} roads drawn)",
        world.map.world.size,
        world.map.world.paths.len()
    );
}

/// Resolves a Unity point whose y is NaN onto the terrain (plus eye height).
fn on_ground(h: &Heights, [x, y, z]: [f32; 3], lift: f32) -> Vec3 {
    let y = if y.is_nan() {
        h.mesh_height(x, z).max(water::OCEAN_LEVEL) + lift
    } else {
        y
    };
    Vec3::from_array(convert::position([x, y, z]))
}

/// `--eye`/`--look`: places the camera once.
fn place_camera_on_map(
    mut view: ResMut<View>,
    terrain: Option<Res<TerrainPatches>>,
    mut camera: Query<&mut Transform, With<Camera3d>>,
) {
    let (Some(eye), Some(t)) = (view.eye, terrain) else {
        return;
    };
    if view.framed {
        return;
    }
    let Ok(mut cam) = camera.single_mut() else {
        return;
    };
    let eye = on_ground(&t.heights, eye, GROUND_EYE);
    let look = view
        .look
        .map_or(Vec3::ZERO, |l| on_ground(&t.heights, l, 0.0));
    *cam = Transform::from_translation(eye).looking_at(look, Vec3::Y);
    view.framed = true;
}

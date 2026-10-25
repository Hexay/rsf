//! `drawlist.json` beside a pass dump: the scene as rsf-game rendered it (camera, and per draw
//! the install mesh/material and its Unity object-to-world matrix), so `shader-oracle reference`
//! can render the same scene with the client's own shaders. All Unity space (left-handed, y up).

use serde::{Deserialize, Serialize};
use std::path::Path;

pub const FILE: &str = "drawlist.json";

/// An object in the client install: bundle section (CAB) name and path id.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AssetKey {
    pub cab: String,
    pub path_id: i64,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Camera {
    pub pos: [f32; 3],
    /// Unity rotation quaternion (x, y, z, w); forward is +z.
    pub rotation: [f32; 4],
    /// Vertical field of view, degrees.
    pub fov_v: f32,
    pub width: u32,
    pub height: u32,
    pub near: f32,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct MeshRef {
    pub mesh: AssetKey,
    pub submesh: u32,
}

/// One draw: indices into `meshes` and `materials`, and the object-to-world matrix as its top
/// three rows (row-major; the last row is 0 0 0 1).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Draw {
    pub mesh: u32,
    pub material: u32,
    pub world: [f32; 12],
    /// `prefab` | `grass` | `shadow_only` (casts the sun shadow, not drawn to the camera).
    pub kind: String,
    /// Renders into the sun's shadow cascades.
    #[serde(default)]
    pub casts_shadows: bool,
}

/// One sun shadow cascade as rsf-game fitted it (Unity space): the light-space ortho box is
/// `2 radius` wide around `origin` (centre of its near face, texel-snapped) and `range` deep
/// along the light's forward.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Cascade {
    pub sphere_centre: [f32; 3],
    pub radius: f32,
    pub texel: f32,
    pub origin: [f32; 3],
    pub range: f32,
}

/// The sun shadow setup of the frame.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct SunShadow {
    /// Unity rotation of the sun light (x, y, z, w); it shines along its +z.
    pub light_rotation: [f32; 4],
    pub strength: f32,
    pub cascades: Vec<Cascade>,
}

/// Beside the list: the ocean's two wave arrays (displacement + Jacobian, then slopes), each
/// `wave_size`² x 2 layers of f16 RGBA, layer-major, rows along Unity z.
pub const OCEAN_WAVES: &str = "ocean_waves.bin";
/// Beside the list: the shore map, `shore_size`² f32 RGBA (direction to shore x, z; signed
/// distance in metres, land negative; terrain height), rows along Unity z.
pub const OCEAN_SHORE: &str = "ocean_shore.bin";

/// The ocean as rsf-game drew it (Unity space).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Ocean {
    /// The WaterSystem's ocean material.
    pub material: AssetKey,
    pub level: f32,
    /// Wave clock (s) of the frame.
    pub time: f32,
    /// Values the client's water code sets as globals, by vanilla name (the Beaufort-blended
    /// look, octave scales, attenuations).
    pub globals: std::collections::BTreeMap<String, [f32; 4]>,
    /// The camera-centred grid: vertex coordinates along x and z, and its centre (x, z).
    pub grid_axis: Vec<f32>,
    pub grid_origin: [f32; 2],
    pub wave_size: u32,
    pub shore_size: u32,
    /// Terrain edge length (m), centred on the world origin.
    pub terrain_size: f32,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct DrawList {
    pub camera: Option<Camera>,
    pub meshes: Vec<MeshRef>,
    pub materials: Vec<AssetKey>,
    pub draws: Vec<Draw>,
    /// Drawn entities without an install source (placeholders, unmapped slots), not listed.
    pub skipped: u32,
    /// The map's terrain was drawn (not listed as draws).
    pub terrain: bool,
    /// The `.map` it was drawn from (the reference rebuilds terrain and its globals from it).
    #[serde(default)]
    pub terrain_map: Option<String>,
    /// Terrain went through the G-buffer (else forward, `--terrain-forward`).
    #[serde(default)]
    pub terrain_deferred: bool,
    /// None: sun shadows off.
    #[serde(default)]
    pub sun_shadow: Option<SunShadow>,
    #[serde(default)]
    pub ocean: Option<Ocean>,
}

impl DrawList {
    pub fn write(&self, dir: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let text = serde_json::to_string(self).map_err(std::io::Error::other)?;
        std::fs::write(dir.join(FILE), text)
    }

    pub fn read(dir: &Path) -> Result<Self, String> {
        let path = dir.join(FILE);
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
    }
}

/// Row-major 4x4 from the stored 3x4.
pub fn world_matrix(w: &[f32; 12]) -> [[f32; 4]; 4] {
    [
        [w[0], w[1], w[2], w[3]],
        [w[4], w[5], w[6], w[7]],
        [w[8], w[9], w[10], w[11]],
        [0.0, 0.0, 0.0, 1.0],
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_through_a_file() -> Result<(), String> {
        let dir = std::env::temp_dir().join(format!("fidelity-drawlist-{}", std::process::id()));
        let key = AssetKey {
            cab: "CAB-x".into(),
            path_id: -7,
        };
        let list = DrawList {
            camera: Some(Camera {
                pos: [1.0, 2.0, 3.0],
                rotation: [0.0, 0.0, 0.0, 1.0],
                fov_v: 75.0,
                width: 8,
                height: 4,
                near: 0.1,
            }),
            meshes: vec![MeshRef {
                mesh: key.clone(),
                submesh: 1,
            }],
            materials: vec![key],
            draws: vec![Draw {
                mesh: 0,
                material: 0,
                world: [1.0, 0.0, 0.0, 5.0, 0.0, 1.0, 0.0, 6.0, 0.0, 0.0, 1.0, 7.0],
                kind: "prefab".into(),
                casts_shadows: true,
            }],
            skipped: 2,
            terrain: true,
            terrain_map: Some("x.map".into()),
            terrain_deferred: true,
            sun_shadow: Some(SunShadow {
                light_rotation: [0.0, 0.0, 0.0, 1.0],
                strength: 1.0,
                cascades: vec![Cascade {
                    sphere_centre: [0.0; 3],
                    radius: 100.0,
                    texel: 0.1,
                    origin: [0.0, 50.0, 0.0],
                    range: 200.2,
                }],
            }),
            ocean: None,
        };
        list.write(&dir).map_err(|e| e.to_string())?;
        assert_eq!(DrawList::read(&dir)?, list);
        assert_eq!(world_matrix(&list.draws[0].world)[1][3], 6.0);
        std::fs::remove_dir_all(&dir).map_err(|e| e.to_string())
    }
}

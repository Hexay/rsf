//! Per-pixel content classes of one of our frames, from its pass dump: rsf-game's materials write
//! a class id into bevy's (otherwise unused) lighting-pass-id target (`class.exr`, values
//! `ID_*`); grass draws after that prepass and leaves the id of the ground under it, so a foliage
//! G-buffer tag over a non-foliage id is grass. Forward passes write no id: sky comes from the
//! dome's depth, water from the ocean plane (it writes no depth) in front of the opaque depth.

use crate::drawlist::DrawList;
use crate::gbuffer::is_foliage_tag;
use crate::passes::decode::{Img, eye_depth};
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::Path;

/// The ids rsf-game's G-buffer shaders write (`rust_surface.wesl`, `rust_terrain.wesl`).
pub const ID_STANDARD: u32 = 1;
pub const ID_TERRAIN_BLEND: u32 = 2;
pub const ID_FOLIAGE: u32 = 3;
pub const ID_TERRAIN: u32 = 4;

/// Rust's ocean surface height (rsf-game `water::OCEAN_LEVEL`).
const OCEAN_LEVEL: f32 = 0.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Class {
    Sky,
    Water,
    Terrain,
    TerrainBlend,
    Prefab,
    PrefabFoliage,
    Grass,
    /// Land beyond the distance threshold, whatever its material.
    Distant,
    /// Forward-only content with no G-buffer id that is neither sky nor water.
    Other,
}

impl Class {
    pub const ALL: [Class; 9] = [
        Class::Sky,
        Class::Water,
        Class::Terrain,
        Class::TerrainBlend,
        Class::Prefab,
        Class::PrefabFoliage,
        Class::Grass,
        Class::Distant,
        Class::Other,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Class::Sky => "sky",
            Class::Water => "water",
            Class::Terrain => "terrain",
            Class::TerrainBlend => "terrain_blend",
            Class::Prefab => "prefab",
            Class::PrefabFoliage => "prefab_foliage",
            Class::Grass => "grass",
            Class::Distant => "distant",
            Class::Other => "other",
        }
    }

    pub fn colour(self) -> [u8; 3] {
        match self {
            Class::Sky => [90, 160, 255],
            Class::Water => [20, 60, 170],
            Class::Terrain => [170, 120, 60],
            Class::TerrainBlend => [150, 150, 150],
            Class::Prefab => [230, 60, 200],
            Class::PrefabFoliage => [30, 160, 40],
            Class::Grass => [160, 255, 60],
            Class::Distant => [255, 230, 120],
            Class::Other => [255, 0, 0],
        }
    }
}

/// Classes at our dump's resolution.
pub struct ClassMap {
    pub w: usize,
    pub h: usize,
    pub px: Vec<Class>,
}

fn load(dir: &Path, file: &str) -> Result<Img, String> {
    Img::load(&dir.join(file))
}

/// Unity camera ray through pixel (x, y) (top row first), scaled so its view-axis length is 1.
fn ray(cam: &crate::drawlist::Camera, x: usize, y: usize, w: usize, h: usize) -> [f32; 3] {
    let t = (cam.fov_v.to_radians() / 2.0).tan();
    let u = ((x as f32 + 0.5) / w as f32 * 2.0 - 1.0) * t * w as f32 / h as f32;
    let v = (1.0 - (y as f32 + 0.5) / h as f32 * 2.0) * t;
    rotate(cam.rotation, [u, v, 1.0])
}

fn rotate(q: [f32; 4], v: [f32; 3]) -> [f32; 3] {
    let (qv, w) = ([q[0], q[1], q[2]], q[3]);
    let cross = |a: [f32; 3], b: [f32; 3]| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    let t = cross(qv, v).map(|c| 2.0 * c);
    let c = cross(qv, t);
    [0, 1, 2].map(|i| v[i] + w * t[i] + c[i])
}

impl ClassMap {
    /// Classifies a pass dump (`<shot-dir>/passes/<scene>`); land past `far_m` is `Distant`.
    pub fn load(dir: &Path, far_m: f32) -> Result<Self, String> {
        let (ids, rt2, depth) = (
            load(dir, "class.exr")?,
            load(dir, "gbuffer2.exr")?,
            load(dir, "depth.exr")?,
        );
        let cam = DrawList::read(dir)?
            .camera
            .ok_or("drawlist.json has no camera")?;
        let inputs: BTreeMap<String, [f32; 4]> = std::fs::read_to_string(dir.join("inputs.json"))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        let near = inputs.get("rsf.near").map_or(cam.near, |v| v[0]);
        let sky_m = inputs.get("rsf.sky_m").map_or(f32::INFINITY, |v| v[0]);
        let (w, h) = (ids.w, ids.h);
        if (rt2.w, rt2.h, depth.w, depth.h) != (w, h, w, h) {
            return Err(format!("{}: dump targets differ in size", dir.display()));
        }
        let mut px = Vec::with_capacity(w * h);
        for y in 0..h {
            for x in 0..w {
                let i = y * w + x;
                let eye = eye_depth(depth.px[i][0], near, None);
                let sky = eye >= sky_m;
                let r = ray(&cam, x, y, w, h);
                let water_t = (OCEAN_LEVEL - cam.pos[1]) / r[1];
                let id = ids.px[i][0].round() as u32;
                let class = if water_t > 0.0 && (sky || water_t < eye) {
                    Class::Water
                } else if sky {
                    Class::Sky
                } else if id == 0 {
                    Class::Other
                } else if eye > far_m {
                    Class::Distant
                } else if is_foliage_tag(rt2.px[i][3]) && id != ID_FOLIAGE {
                    Class::Grass
                } else {
                    match id {
                        ID_TERRAIN => Class::Terrain,
                        ID_TERRAIN_BLEND => Class::TerrainBlend,
                        ID_FOLIAGE => Class::PrefabFoliage,
                        _ => Class::Prefab,
                    }
                };
                px.push(class);
            }
        }
        Ok(Self { w, h, px })
    }

    /// Nearest-neighbour onto a `w` x `h` frame that ours was resized to and zoomed by `k`
    /// (`Frame::resized` then `Frame::zoomed`), so classes line up with the compared pixels.
    pub fn projected(&self, w: usize, h: usize, k: f32) -> Vec<Class> {
        let (cx, cy) = (w as f32 / 2.0, h as f32 / 2.0);
        let (sx, sy) = (self.w as f32 / w as f32, self.h as f32 / h as f32);
        let mut out = Vec::with_capacity(w * h);
        for y in 0..h {
            let fy = cy + (y as f32 + 0.5 - cy) / k;
            let oy = ((fy * sy) as usize).min(self.h - 1);
            for x in 0..w {
                let fx = cx + (x as f32 + 0.5 - cx) / k;
                let ox = ((fx * sx) as usize).min(self.w - 1);
                out.push(self.px[oy * self.w + ox]);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotation_and_projection() {
        let yaw90 = [
            0.0,
            (0.5f32 * std::f32::consts::FRAC_PI_2).sin(),
            0.0,
            (0.5f32 * std::f32::consts::FRAC_PI_2).cos(),
        ];
        let r = rotate(yaw90, [0.0, 0.0, 1.0]);
        assert!((r[0] - 1.0).abs() < 1e-6 && r[2].abs() < 1e-6, "{r:?}");
        let m = ClassMap {
            w: 2,
            h: 1,
            px: vec![Class::Sky, Class::Water],
        };
        assert_eq!(
            m.projected(4, 2, 1.0),
            [Class::Sky, Class::Sky, Class::Water, Class::Water].repeat(2)
        );
    }
}

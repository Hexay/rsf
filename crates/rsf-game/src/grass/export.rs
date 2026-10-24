//! The grass as drawn this frame, one Unity object-to-world matrix per surviving instance, for
//! the `--dump-passes` draw list. Mirrors `rust_grass.wesl`'s vertex shader (distance fade,
//! shrink, pivot frame); wind is left out.

use super::place::GrassInstance;
use super::render::GrassDraw;
use super::{FULL_DENSITY, GrassSet, GrassSettings};
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use fidelity::drawlist::AssetKey;

#[derive(SystemParam)]
pub struct GrassScene<'w, 's> {
    set: Option<Res<'w, GrassSet>>,
    settings: Option<Res<'w, GrassSettings>>,
    draws: Query<'w, 's, &'static GrassDraw>,
}

pub struct GrassItem<'a> {
    pub mesh: &'a AssetKey,
    pub material: &'a AssetKey,
    pub world: [f32; 12],
}

impl GrassScene<'_, '_> {
    /// Every instance the vertex shader keeps for a camera at `eye` (Bevy space), in visible
    /// chunks only.
    pub fn items(&self, eye: Vec3) -> Vec<GrassItem<'_>> {
        let (Some(set), Some(settings)) = (&self.set, &self.settings) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for d in self.draws.iter().filter(|d| d.visible) {
            let p = d.placement as usize;
            let (Some(keys), Some(lods)) = (set.keys.get(p), set.lods.get(p)) else {
                continue;
            };
            let Some(lod) = lods.iter().position(|h| h.id() == d.mesh) else {
                continue;
            };
            for i in d.instances.iter() {
                if let Some(world) = instance_world(i, eye, settings.distance) {
                    out.push(GrassItem {
                        mesh: &keys.meshes[lod],
                        material: &keys.material,
                        world,
                    });
                }
            }
        }
        out
    }
}

fn saturate(x: f32) -> f32 {
    x.clamp(0.0, 1.0)
}

/// The instance's Unity object-to-world rows, or None when the distance fade drops it.
pub fn instance_world(i: &GrassInstance, eye: Vec3, far: f32) -> Option<[f32; 12]> {
    let pivot = Vec3::from_array(i.pos);
    let d = eye.distance(pivot);
    let s = saturate((d - far) / (FULL_DENSITY - far));
    let fade = s * s * (3.0 - 2.0 * s);
    let [density, index, distance_scaling] = [i.density, i.index, i.distance_scaling];
    let dens = density * fade;
    if i.rand >= dens || index >= dens.floor().max(1.0) {
        return None;
    }
    let r = i.rand / dens;
    let sv = i.scale * saturate((fade - r) / (1.0 - r));
    let sh = sv * (1.0 + saturate(d / far) * (distance_scaling - 1.0));
    let up = Vec3::new(i.up[0], 1.0, i.up[1]).normalize();
    let a = i.rotation * std::f32::consts::TAU;
    let ax = up.cross(Vec3::new(-a.cos(), 0.0, a.sin())).normalize();
    let az = ax.cross(up);
    let pu = Vec3::new(pivot.x, pivot.y, -pivot.z);
    let (cx, cy, cz) = (ax * sh, up * sv, az * sh);
    Some([
        cx.x, cy.x, cz.x, pu.x, cx.y, cy.y, cz.y, pu.y, cx.z, cy.z, cz.z, pu.z,
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn instance(rand: f32) -> GrassInstance {
        GrassInstance {
            pos: [10.0, 2.0, -20.0],
            rotation: 0.0,
            up: [0.0, 0.0],
            scale: 1.5,
            rand,
            density: 1.0,
            index: 0.0,
            distance_scaling: 1.0,
            tint: [255; 4],
        }
    }

    #[test]
    fn near_instances_keep_scale_and_pivot() {
        let w = instance_world(&instance(0.0), Vec3::new(10.0, 3.0, -21.0), 60.0);
        // Upright: y column = up * scale, pivot back in Unity z.
        let upright =
            |w: &[f32; 12]| (w[5] - 1.5).abs() < 1e-5 && w[1].abs() < 1e-5 && w[9].abs() < 1e-5;
        assert!(
            w.is_some_and(|w| upright(&w) && [w[3], w[7], w[11]] == [10.0, 2.0, 20.0]),
            "{w:?}"
        );
    }

    #[test]
    fn faded_instances_drop() {
        assert!(instance_world(&instance(0.5), Vec3::new(10.0, 3.0, -100.0), 60.0).is_none());
    }
}

//! Per-cascade caster culling after bevy's frustum test: vanilla's blend culling (Unity drops a
//! caster from cascade i when its bounds lie inside the previous cascade's sphere scaled by
//! `shadowCascadeBlendCullingFactor`) and casters under `MIN_TEXELS` of the cascade's texel.
//! docs/client/FIDELITY.md § RRP shadows.

use super::cascades::CASCADES;
use crate::view::Sun;
use bevy::camera::primitives::Aabb;
use bevy::camera::visibility::CascadesVisibleEntities;
use bevy::light::SimulationLightSystems;
use bevy::prelude::*;

/// `max(0, 0.8 - cascadeFade)`, cascadeFade 0.497 (the pipeline asset).
const BLEND_CULL_FACTOR: f32 = 0.303;
/// Bounding diameter in texels below which a caster is dropped: frames stayed bit-identical
/// at 2 (spawn_square, hill_slope, 2026-10-24).
const MIN_TEXELS: f32 = 2.0;

/// One cascade's culling sphere (unsnapped centre, radius) and texel size, metres; its ortho
/// box's near-face centre and depth (for the pass dump).
#[derive(Clone, Copy, Default)]
pub struct CascadeSphere {
    pub centre: Vec3,
    pub radius: f32,
    pub texel: f32,
    pub origin: Vec3,
    pub range: f32,
}

/// This frame's cascades per camera, from `shadow::fit_cascades`.
#[derive(Resource, Default)]
pub struct CascadeSpheres(pub Vec<(Entity, [CascadeSphere; CASCADES])>);

/// Casters per cascade before and after `cull_casters` (first camera), for `--gpu-timings`.
#[derive(Resource, Default)]
pub struct CasterCounts {
    pub before: [usize; CASCADES],
    pub after: [usize; CASCADES],
}

pub fn add_caster_cull(app: &mut App) {
    app.init_resource::<CascadeSpheres>()
        .init_resource::<CasterCounts>()
        .add_systems(
            PostUpdate,
            cull_casters.after(SimulationLightSystems::CheckLightVisibility),
        );
}

/// World-space bounding sphere of a mesh's (possibly rotated and scaled) AABB.
fn world_sphere(aabb: &Aabb, t: &GlobalTransform) -> (Vec3, f32) {
    let a = t.affine();
    let centre = Vec3::from(a.transform_point3a(aabb.center));
    let m = a.matrix3;
    let he = aabb.half_extents;
    let world_he = m.x_axis.abs() * he.x + m.y_axis.abs() * he.y + m.z_axis.abs() * he.z;
    (centre, world_he.length())
}

fn keep(i: usize, s: &[CascadeSphere; CASCADES], centre: Vec3, radius: f32) -> bool {
    if 2.0 * radius < MIN_TEXELS * s[i].texel {
        return false;
    }
    i == 0 || centre.distance(s[i - 1].centre) + radius > BLEND_CULL_FACTOR * s[i - 1].radius
}

pub fn cull_casters(
    spheres: Res<CascadeSpheres>,
    mut counts: ResMut<CasterCounts>,
    mut sun: Query<&mut CascadesVisibleEntities, With<Sun>>,
    bounds: Query<(&Aabb, &GlobalTransform)>,
) {
    for mut vis in &mut sun {
        for (n, (view, s)) in spheres.0.iter().enumerate() {
            let Some(lists) = vis.entities.get_mut(view) else {
                continue;
            };
            for (i, list) in lists.iter_mut().enumerate().take(CASCADES) {
                let before = list.entities.len();
                list.entities.retain(|e| {
                    bounds.get(*e).ok().is_none_or(|(a, t)| {
                        let (c, r) = world_sphere(a, t);
                        keep(i, s, c, r)
                    })
                });
                if n == 0 {
                    counts.before[i] = before;
                    counts.after[i] = list.entities.len();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn culls_small_and_inner_casters_only() {
        let s = std::array::from_fn(|i| CascadeSphere {
            radius: 100.0 * 2f32.powi(i as i32),
            texel: 0.1 * 2f32.powi(i as i32),
            ..default()
        });
        assert!(keep(0, &s, Vec3::ZERO, 0.2));
        assert!(!keep(0, &s, Vec3::ZERO, 0.05), "under 2 texels");
        // Inside 0.303 x cascade 0's radius: cascade 1 drops it, cascade 0 keeps it.
        assert!(!keep(1, &s, Vec3::X * 10.0, 1.0));
        assert!(keep(1, &s, Vec3::X * 40.0, 1.0));
    }
}

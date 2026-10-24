//! RRP's directional shadow cascades: slices from the pipeline asset's ratios and Unity's stable
//! fit (the minimal sphere around each frustum slice; an ortho box of the sphere's diameter,
//! snapped to whole texels in light space). The fit is Unity native code, so this is a
//! reconstruction: docs/client/FIDELITY.md § RRP shadows.

use bevy::math::{Mat4, Quat, Vec3, Vec4};

pub const CASCADES: usize = 4;
/// `settings.shadows.maxDistance` of the client's RustRenderPipelineAsset.
pub const MAX_DISTANCE: f32 = 1000.0;
const RATIOS: [f32; 3] = [0.1, 0.25, 0.5];
/// One cascade's tile of the asset's 4096² atlas (2 x 2 tiles).
pub const TILE: u32 = 2048;
/// The sun Light's shadowNearPlane: the ortho near plane sits this far past the sphere.
const NEAR_PLANE_OFFSET: f32 = 0.2;
/// Caster culling reaches this much further toward the sun than the near plane: casters there
/// still shadow the slice (depth clamp pancakes them onto the near plane, as vanilla's caster VS).
const CULL_EXTEND: f32 = 2000.0;

/// The camera as the fit sees it (Bevy world space, vertical FOV in radians).
#[derive(Debug, Clone, Copy)]
pub struct CameraPose {
    pub position: Vec3,
    pub forward: Vec3,
    pub vfov: f32,
    pub aspect: f32,
    pub near: f32,
    pub far: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct CascadeFit {
    /// Culling/selection sphere (unsnapped), world space.
    pub centre: Vec3,
    pub radius: f32,
    /// Shadow-map texel size in metres.
    pub texel: f32,
    pub world_from_cascade: Mat4,
    pub clip_from_cascade: Mat4,
    pub clip_from_world: Mat4,
    /// `clip_from_world` with the near plane `CULL_EXTEND` further toward the sun.
    pub cull_from_world: Mat4,
}

/// Camera near plane and the slice ends along the view axis.
pub fn slice_bounds(near: f32, far: f32) -> [f32; CASCADES + 1] {
    let d = MAX_DISTANCE.min(far);
    [near, d * RATIOS[0], d * RATIOS[1], d * RATIOS[2], d]
}

/// Centre distance along the view axis and radius of the smallest sphere around the frustum slice
/// `[n, f]`; `k2` = tan²(vfov/2)·(1 + aspect²) (a slice corner sits at `z·sqrt(k2)` off axis).
pub fn slice_sphere(n: f32, f: f32, k2: f32) -> (f32, f32) {
    let z = (n + f) * (1.0 + k2) / 2.0;
    if z > f {
        (f, k2.sqrt() * f)
    } else {
        (z, ((z - n).powi(2) + k2 * n * n).sqrt())
    }
}

/// Reverse-Z orthographic projection of a `2r`-wide box, `range` deep behind its near plane.
fn ortho(r: f32, range: f32) -> Mat4 {
    Mat4::from_cols(
        Vec4::new(1.0 / r, 0.0, 0.0, 0.0),
        Vec4::new(0.0, 1.0 / r, 0.0, 0.0),
        Vec4::new(0.0, 0.0, 1.0 / range, 0.0),
        Vec4::new(0.0, 0.0, 1.0, 1.0),
    )
}

/// The four cascades for a camera and the sun's rotation (its light looks down local -Z).
pub fn fit(cam: &CameraPose, light: Quat) -> [CascadeFit; CASCADES] {
    let k2 = (cam.vfov * 0.5).tan().powi(2) * (1.0 + cam.aspect * cam.aspect);
    let bounds = slice_bounds(cam.near, cam.far);
    let world_from_light = Mat4::from_quat(light);
    let light_from_world = world_from_light.transpose();
    std::array::from_fn(|i| {
        let (z, r) = slice_sphere(bounds[i], bounds[i + 1], k2);
        let centre = cam.position + cam.forward * z;
        let texel = 2.0 * r / TILE as f32;
        let c = light_from_world.transform_point3(centre);
        let near_centre = Vec3::new(
            (c.x / texel).floor() * texel,
            (c.y / texel).floor() * texel,
            c.z + r + NEAR_PLANE_OFFSET,
        );
        let range = 2.0 * r + NEAR_PLANE_OFFSET;
        let cascade_from_world = Mat4::from_translation(-near_centre) * light_from_world;
        let clip_from_cascade = ortho(r, range);
        let cull_from_world = ortho(r, range + CULL_EXTEND)
            * Mat4::from_translation(-(near_centre + Vec3::Z * CULL_EXTEND))
            * light_from_world;
        CascadeFit {
            centre,
            radius: r,
            texel,
            world_from_cascade: world_from_light * Mat4::from_translation(near_centre),
            clip_from_cascade,
            clip_from_world: clip_from_cascade * cascade_from_world,
            cull_from_world,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cam() -> CameraPose {
        CameraPose {
            position: Vec3::new(10.0, 20.0, 30.0),
            forward: Vec3::NEG_Z,
            vfov: 90f32.to_radians(),
            aspect: 16.0 / 9.0,
            near: 0.2,
            far: 1500.0,
        }
    }

    #[test]
    fn spheres_enclose_their_slices() {
        let k2 = (45f32.to_radians().tan()).powi(2) * (1.0 + (16.0f32 / 9.0).powi(2));
        let b = slice_bounds(0.2, 1500.0);
        assert_eq!(b, [0.2, 100.0, 250.0, 500.0, 1000.0]);
        for i in 0..CASCADES {
            let (z, r) = slice_sphere(b[i], b[i + 1], k2);
            for d in [b[i], b[i + 1]] {
                let corner = (d * d * k2 + (d - z).powi(2)).sqrt();
                assert!(corner <= r * 1.0001, "cascade {i}: corner {corner} > r {r}");
            }
        }
        // vfov 90 at 16:9 (SPEC example): cascade 0 radius 204 m.
        assert!((slice_sphere(0.2, 100.0, k2).1 - 204.0).abs() < 1.0);
    }

    #[test]
    fn sphere_maps_inside_the_cascade() {
        let light = Quat::from_rotation_x(-1.0);
        for c in fit(&cam(), light) {
            let ndc = c.clip_from_world.project_point3(c.centre);
            assert!(ndc.x.abs() < 0.01 && ndc.y.abs() < 0.01, "{ndc}");
            assert!(ndc.z > 0.0 && ndc.z < 1.0, "{ndc}");
            // The sphere's point nearest the sun lands just behind the near plane (z ~ 1).
            let to_sun = light * Vec3::Z;
            let top = c.clip_from_world.project_point3(c.centre + to_sun * c.radius);
            assert!(top.z < 1.0 && top.z > 0.99, "{top}");
            let cull = c.cull_from_world.project_point3(c.centre + to_sun * (c.radius + 500.0));
            assert!(cull.z > 0.0 && cull.z < 1.0, "{cull}");
        }
    }
}

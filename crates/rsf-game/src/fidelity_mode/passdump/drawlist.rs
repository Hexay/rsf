//! `drawlist.json`: the frame's camera and every drawn prefab submesh and grass instance with
//! its install mesh/material and Unity object-to-world matrix (`fidelity::drawlist`), for
//! `shader-oracle reference`.

use crate::convert;
use crate::fidelity_mode::Fidelity;
use crate::grass::export::GrassScene;
use crate::rrp::{CascadeSpheres, RrpInputs};
use crate::spawn::DrawOrigin;
use crate::terrain::WorldMap;
use crate::view::Sun;
use bevy::camera::visibility::RenderLayers;
use bevy::ecs::system::SystemParam;
use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use fidelity::drawlist::{AssetKey, Camera, Cascade, Draw, DrawList, MeshRef, SunShadow};
use std::collections::HashMap;
use std::path::Path;

type DrawItem = (
    Entity,
    &'static DrawOrigin,
    &'static GlobalTransform,
    &'static InheritedVisibility,
    &'static ViewVisibility,
    Option<&'static RenderLayers>,
    Has<NotShadowCaster>,
);

#[derive(SystemParam)]
pub struct SceneDraws<'w, 's> {
    draws: Query<'w, 's, DrawItem>,
    probe_only: Option<Res<'w, crate::rrp::ProbeOnlyVisible>>,
    grass: GrassScene<'w, 's>,
    world: Option<Res<'w, WorldMap>>,
    terrain_deferred: Option<Res<'w, crate::rrp::TerrainInGBuffer>>,
    fidelity: Res<'w, Fidelity>,
    camera: Query<'w, 's, (&'static GlobalTransform, &'static Projection), With<Camera3d>>,
    cascades: Option<Res<'w, CascadeSpheres>>,
    rrp: Option<Res<'w, RrpInputs>>,
    sun: Query<'w, 's, &'static GlobalTransform, With<Sun>>,
    ocean: crate::water::dump::OceanScene<'w, 's>,
}

/// Unity object-to-world rows of a Bevy transform: the Z mirror on both sides (`convert`).
fn unity_rows(t: &GlobalTransform) -> [f32; 12] {
    let mirror = Mat4::from_scale(Vec3::new(1.0, 1.0, -1.0));
    let m = mirror * t.to_matrix() * mirror;
    let r = |i: usize| m.row(i).to_array();
    let [a, b, c] = [r(0), r(1), r(2)];
    [
        a[0], a[1], a[2], a[3], b[0], b[1], b[2], b[3], c[0], c[1], c[2], c[3],
    ]
}

#[derive(Default)]
struct Builder {
    list: DrawList,
    meshes: HashMap<MeshRef, u32>,
    materials: HashMap<AssetKey, u32>,
}

impl Builder {
    fn push(&mut self, mesh: MeshRef, material: &AssetKey, world: [f32; 12], kind: &str, casts: bool) {
        let n = self.list.meshes.len() as u32;
        let mesh = *self.meshes.entry(mesh.clone()).or_insert_with(|| {
            self.list.meshes.push(mesh);
            n
        });
        let n = self.list.materials.len() as u32;
        let material = *self.materials.entry(material.clone()).or_insert_with(|| {
            self.list.materials.push(material.clone());
            n
        });
        self.list.draws.push(Draw {
            mesh,
            material,
            world,
            kind: kind.into(),
            casts_shadows: casts,
        });
    }

    /// The list with tables and draws in a fixed order: ECS iteration order differs run to run,
    /// and a byte-identical dump of the same scene lets `tools/fidelity/loop.sh` reuse the
    /// reference render.
    fn into_canonical(self) -> DrawList {
        let mut l = self.list;
        let mut meshes = l.meshes.clone();
        let mut materials = l.materials.clone();
        meshes.sort();
        materials.sort();
        let mesh_at: HashMap<&MeshRef, u32> = meshes.iter().zip(0..).collect();
        let mat_at: HashMap<&AssetKey, u32> = materials.iter().zip(0..).collect();
        for d in &mut l.draws {
            d.mesh = mesh_at[&l.meshes[d.mesh as usize]];
            d.material = mat_at[&l.materials[d.material as usize]];
        }
        l.draws.sort_by(|a, b| {
            let key = |d: &Draw| (d.kind.clone(), d.material, d.mesh, d.world.map(f32::to_bits));
            key(a).cmp(&key(b))
        });
        l.meshes = meshes;
        l.materials = materials;
        l
    }
}

impl SceneDraws<'_, '_> {
    pub fn build(&self) -> DrawList {
        let mut b = Builder::default();
        let mut eye = Vec3::ZERO;
        if let Ok((t, Projection::Perspective(p))) = self.camera.single() {
            eye = t.translation();
            let (_, rot, _) = t.to_scale_rotation_translation();
            b.list.camera = Some(Camera {
                pos: convert::position(eye.to_array()),
                rotation: convert::rotation(rot.to_array()).to_array(),
                fov_v: p.fov.to_degrees(),
                width: self.fidelity.run.width,
                height: self.fidelity.run.height,
                near: p.near,
            });
        }
        // ViewVisibility also covers what only the sun's cascades see.
        let probe_only = self.probe_only.as_deref();
        for (e, origin, t, inherited, view, layers, no_shadow) in &self.draws {
            // The camera sees layer 0 only; `ShadowsOnly` draws live on another.
            let shadow_only = layers.is_some_and(|l| !l.intersects(&RenderLayers::layer(0)));
            let seen = view.get() && !crate::rrp::ProbeOnlyVisible::contains(probe_only, e);
            if !inherited.get() || !seen || (shadow_only && no_shadow) {
                continue;
            }
            let Some(material) = &origin.0.material else {
                b.list.skipped += 1;
                continue;
            };
            let mesh = MeshRef {
                mesh: origin.0.mesh.clone(),
                submesh: origin.0.submesh,
            };
            let kind = if shadow_only { "shadow_only" } else { "prefab" };
            b.push(mesh, material, unity_rows(t), kind, !no_shadow);
        }
        // Our grass casts no shadow.
        for g in self.grass.items(eye) {
            let mesh = MeshRef {
                mesh: g.mesh.clone(),
                submesh: 0,
            };
            b.push(mesh, g.material, g.world, "grass", false);
        }
        b.list.terrain = self.world.is_some();
        b.list.terrain_map = self.world.as_ref().and_then(|w| w.path.clone());
        b.list.terrain_deferred = self.terrain_deferred.is_some();
        b.list.sun_shadow = self.sun_shadow();
        b.list.ocean = self.ocean.describe();
        b.into_canonical()
    }

    /// The first camera's cascades in Unity space.
    fn sun_shadow(&self) -> Option<SunShadow> {
        let (_, spheres) = self.cascades.as_ref()?.0.first()?;
        let (_, rot, _) = self.sun.single().ok()?.to_scale_rotation_translation();
        let p = |v: Vec3| convert::position(v.to_array());
        Some(SunShadow {
            light_rotation: convert::rotation(rot.to_array()).to_array(),
            strength: self.rrp.as_ref().map_or(1.0, |r| r.params.shadow_fade.w),
            cascades: spheres
                .iter()
                .map(|s| Cascade {
                    sphere_centre: p(s.centre),
                    radius: s.radius,
                    texel: s.texel,
                    origin: p(s.origin),
                    range: s.range,
                })
                .collect(),
        })
    }

    pub fn write(&self, dir: &Path) {
        if let Err(e) = self.build().write(dir) {
            warn!(
                "fidelity: {}: {e}",
                dir.join(fidelity::drawlist::FILE).display()
            );
        }
        self.ocean.write_data(dir);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unity_rows_undo_the_mirror() {
        let unity_pos = [1.0, 2.0, 3.0];
        let unity_rot = Quat::from_rotation_y(0.5).to_array();
        let t = convert::transform(unity_pos, unity_rot, [2.0, 2.0, 2.0]);
        let rows = unity_rows(&GlobalTransform::from(t));
        let want = Mat4::from_scale_rotation_translation(
            Vec3::splat(2.0),
            Quat::from_array(unity_rot),
            Vec3::from_array(unity_pos),
        );
        for i in 0..3 {
            let r = want.row(i).to_array();
            assert!(
                (0..4).all(|c| (rows[i * 4 + c] - r[c]).abs() < 1e-5),
                "row {i}"
            );
        }
    }
}

//! `drawlist.json`: the frame's camera and every drawn prefab submesh and grass instance with
//! its install mesh/material and Unity object-to-world matrix (`fidelity::drawlist`), for
//! `shader-oracle reference`.

use crate::convert;
use crate::fidelity_mode::Fidelity;
use crate::grass::export::GrassScene;
use crate::spawn::DrawOrigin;
use crate::terrain::WorldMap;
use bevy::camera::visibility::RenderLayers;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use fidelity::drawlist::{AssetKey, Camera, Draw, DrawList, MeshRef};
use std::collections::HashMap;
use std::path::Path;

type DrawItem = (
    &'static DrawOrigin,
    &'static GlobalTransform,
    &'static InheritedVisibility,
    &'static ViewVisibility,
    Option<&'static RenderLayers>,
);

#[derive(SystemParam)]
pub struct SceneDraws<'w, 's> {
    draws: Query<'w, 's, DrawItem>,
    grass: GrassScene<'w, 's>,
    world: Option<Res<'w, WorldMap>>,
    fidelity: Res<'w, Fidelity>,
    camera: Query<'w, 's, (&'static GlobalTransform, &'static Projection), With<Camera3d>>,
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
    fn push(&mut self, mesh: MeshRef, material: &AssetKey, world: [f32; 12], kind: &str) {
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
        for (origin, t, inherited, view, layers) in &self.draws {
            // The camera sees layer 0 only; `ShadowsOnly` draws live on another.
            let shadow_only = layers.is_some_and(|l| !l.intersects(&RenderLayers::layer(0)));
            if !inherited.get() || !view.get() || shadow_only {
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
            b.push(mesh, material, unity_rows(t), "prefab");
        }
        for g in self.grass.items(eye) {
            let mesh = MeshRef {
                mesh: g.mesh.clone(),
                submesh: 0,
            };
            b.push(mesh, g.material, g.world, "grass");
        }
        b.list.terrain = self.world.is_some();
        b.into_canonical()
    }

    pub fn write(&self, dir: &Path) {
        if let Err(e) = self.build().write(dir) {
            warn!(
                "fidelity: {}: {e}",
                dir.join(fidelity::drawlist::FILE).display()
            );
        }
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

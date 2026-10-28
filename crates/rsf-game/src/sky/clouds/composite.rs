//! Sets the dome material's cloud inputs (`sky::cloud_composite`): march output, far-field
//! atmosphere, and the composite's colour scales from the frame's globals.

use super::CloudGlobals;
use super::images::CloudImageSet;
use crate::sky::cloud_composite::CloudCompositeUniform;
use crate::sky::dome::{SkyDome, SkyMaterial};
use bevy::math::Vec4;
use bevy::prelude::*;

pub fn update_material(
    globals: Res<CloudGlobals>,
    set: Option<Res<CloudImageSet>>,
    domes: Query<&MeshMaterial3d<SkyMaterial>, With<SkyDome>>,
    mut materials: ResMut<Assets<SkyMaterial>>,
) {
    let Some(set) = set else { return };
    let g = &globals.0;
    if g.is_empty() {
        return;
    }
    let x = |k: &str| g.get(k).map_or(0.0, |v| v[0]);
    let uniform = CloudCompositeUniform {
        misc: Vec4::new(1.0, x("_TOD_LerpValue"), set.full.x as f32, set.full.y as f32),
        scale: Vec4::new(
            x("_VolumeCloudsSunColorScale"),
            x("_VolumeCloudsMoonColorScale"),
            x("_VolumeCloudsMoonSaturation"),
            x("_VolumeCloudsAmbientColorScale"),
        ),
        flags: Vec4::new(x("_VolumeCloudsAmbientSaturation"), x("_VCloudsSunContrast"), x("_VCloudsSunFogginess"), 0.0),
    };
    for h in &domes {
        if let Some(mut m) = materials.get_mut(&h.0) {
            m.clouds = uniform;
            m.cloud_tex = Some(set.handles.upscaled.clone());
            m.far_field = Some(set.handles.far_field.clone());
        }
    }
}

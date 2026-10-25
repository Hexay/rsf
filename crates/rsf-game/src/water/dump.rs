//! The ocean in a fidelity pass dump (`fidelity::drawlist::Ocean` plus its wave and shore files),
//! so `shader-oracle reference` draws vanilla's ocean over the same grid with the same waves.

use super::{OCEAN_LEVEL, Ocean, OceanSurface, grid};
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use fidelity::drawlist::{OCEAN_SHORE, OCEAN_WAVES, Ocean as DumpedOcean};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(SystemParam)]
pub struct OceanScene<'w, 's> {
    ocean: Option<Res<'w, Ocean>>,
    surface: Query<'w, 's, &'static GlobalTransform, With<OceanSurface>>,
    images: Res<'w, Assets<Image>>,
}

impl OceanScene<'_, '_> {
    /// The ocean's entry for `drawlist.json`; None before the ocean is loaded.
    pub fn describe(&self) -> Option<DumpedOcean> {
        let o = self.ocean.as_ref()?;
        let p = self.surface.single().ok()?.translation();
        let l = &o.look;
        let mut g = BTreeMap::new();
        g.insert("_Water_OceanColor".into(), l.color);
        g.insert("_Water_OceanSpecColor".into(), [l.spec[0], l.spec[1], l.spec[2], 0.0]);
        g.insert("_Water_OceanSmoothness".into(), [l.smoothness, 0.0, 0.0, 0.0]);
        g.insert("_FoamAmount".into(), [l.foam_amount, 0.0, 0.0, 0.0]);
        g.insert("_FoamScale".into(), [l.foam_scale, 0.0, 0.0, 0.0]);
        g.insert("_FoamColor".into(), l.foam_color);
        g.insert("_BaseFoamColor".into(), l.base_foam_color);
        let s = o.octave_scales;
        g.insert("_OceanOctaveScale".into(), [s[0], s[1], s[2], 0.0]);
        g.insert("_DeepOceanDistanceAtten".into(), [o.atten[0], 0.0, 0.0, 0.0]);
        g.insert("_DeepOceanDepthAtten".into(), [o.atten[1], 0.0, 0.0, 0.0]);
        g.insert("_OceanWaterLevel".into(), [OCEAN_LEVEL, 0.0, 0.0, 0.0]);
        Some(DumpedOcean {
            material: o.material_key.clone(),
            level: OCEAN_LEVEL,
            time: if o.time.is_finite() { o.time } else { 0.0 },
            globals: g,
            grid_axis: grid::axis(&grid::OCEAN_GRID),
            grid_origin: [p.x, -p.z],
            wave_size: super::sim::SIZE as u32,
            shore_size: o.shore.size as u32,
            terrain_size: o.terrain_size,
        })
    }

    /// Writes the wave and shore files beside `drawlist.json`.
    pub fn write_data(&self, dir: &Path) {
        let Some(o) = self.ocean.as_ref() else { return };
        let data = |h: &Handle<Image>| self.images.get(h).and_then(|i| i.data.clone()).unwrap_or_default();
        let mut waves = data(&o.displacement);
        waves.extend_from_slice(&data(&o.slopes));
        let shore: Vec<u8> = o.shore.texels.iter().flatten().flat_map(|v| v.to_le_bytes()).collect();
        for (file, bytes) in [(OCEAN_WAVES, waves), (OCEAN_SHORE, shore)] {
            if let Err(e) = std::fs::write(dir.join(file), bytes) {
                warn!("fidelity: {}: {e}", dir.join(file).display());
            }
        }
    }
}

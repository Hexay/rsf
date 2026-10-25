//! The ocean's lighting in vanilla's units, from the evaluated sky: the sun as RRP's
//! `_LightColor` (its Lambert divides by pi, `crate::rrp::inputs`), the flat ambient (SH band 0,
//! which the domain shader evaluates towards +y) and the sky reflection probe.

use super::Ocean;
use super::material::OceanMaterial;
use crate::lighting::{SkyReflection, UNITY_TO_BEVY, ambient_linear, sun_linear};
use crate::sky::{SkyNow, envmap};
use bevy::prelude::*;

pub fn light_ocean(
    now: Option<Res<SkyNow>>,
    reflection: Option<Res<SkyReflection>>,
    ocean: Option<Res<Ocean>>,
    mut materials: ResMut<Assets<OceanMaterial>>,
) {
    let (Some(ocean), Some(now)) = (ocean, now) else {
        return;
    };
    // Touching the material re-uploads it: only when an input moved.
    if !(ocean.is_added() || now.is_changed() || reflection.as_ref().is_some_and(|r| r.is_changed())) {
        return;
    }
    let Some(mut m) = materials.get_mut(&ocean.material) else {
        return;
    };
    let f = &now.frame;
    let p = &mut m.params;
    p.sun_dir = Vec3::from_array(f.light_dir).normalize_or_zero().extend(0.0);
    p.sun = (Vec3::from_array(sun_linear(f)) * std::f32::consts::PI).extend(1.0);
    p.ambient = Vec3::from_array(ambient_linear(f)).extend(0.0);
    p.probe = Vec4::new(UNITY_TO_BEVY, (envmap::VANILLA_PROBE_FACE / envmap::FACE as f32).log2(), 0.0, 0.0);
    if let Some(r) = reflection.filter(|r| r.0 != m.sky) {
        m.sky = r.0.clone();
    }
}

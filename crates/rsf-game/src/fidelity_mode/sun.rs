//! The scene clock (`SunClock`) and a plain solar-position fallback. With the client's TOD data
//! loaded, `crate::sky` reads `SunClock` as its offline clock and `crate::lighting` overwrites
//! what `apply_sun_clock` writes (TOD's model at the data's latitude); this model only remains
//! for installs without the sky data.

use crate::convert;
use crate::view::Sun;
use bevy::prelude::*;
use std::collections::HashMap;

/// Fallback only; the real latitude comes from TOD_Sky (`crate::sky`).
pub const LATITUDE_DEG: f32 = 0.0;
/// Illuminance at the zenith; view.rs's fixed sun uses the same.
const NOON_LUX: f32 = 8_000.0;

/// Unit vector toward the sun in Unity space (+x east, +y up, +z north).
pub fn sun_direction(hours: f32, day_of_year: u32, latitude_deg: f32) -> [f32; 3] {
    let decl = (-23.44f32).to_radians()
        * (std::f32::consts::TAU * (day_of_year as f32 + 10.0) / 365.0).cos();
    let h = (15.0 * (hours - 12.0)).to_radians();
    let lat = latitude_deg.to_radians();
    let x = -decl.cos() * h.sin();
    let y = lat.sin() * decl.sin() + lat.cos() * decl.cos() * h.cos();
    let z = lat.cos() * decl.sin() - lat.sin() * decl.cos() * h.cos();
    let len = (x * x + y * y + z * z).sqrt();
    [x / len, y / len, z / len]
}

/// Direct sunlight fading out over the last few degrees above the horizon; 0 at night.
pub fn sun_illuminance(dir: [f32; 3]) -> f32 {
    NOON_LUX * (dir[1] * 6.0).clamp(0.0, 1.0)
}

/// The hours and day the sun should show; changed by the scene loop or the server clock.
#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct SunClock {
    pub hours: f32,
    pub day_of_year: u32,
}

/// Offline scenes' `weather.<key>` overrides, as the live director replicates them; `crate::sky`
/// reads them when no server feed exists.
#[derive(Resource, Debug, Clone, Default, PartialEq)]
pub struct SceneWeather(pub HashMap<String, String>);

impl SceneWeather {
    pub fn of(scene: &fidelity::scenes::Scene) -> Self {
        Self(
            scene
                .weather
                .iter()
                .map(|(k, v)| (format!("weather.{k}"), v.to_string()))
                .collect(),
        )
    }
}

/// Offline scenes' pinned EnvSync `engineTime` (seconds), as the live director sends it;
/// `crate::sky::clouds` reads it when no server feed exists.
#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct SceneEngineTime(pub f32);

/// Points the `Sun` light along the clock's direction when the clock changes.
pub fn apply_sun_clock(
    clock: Res<SunClock>,
    mut sun: Query<(&mut Transform, &mut DirectionalLight), With<Sun>>,
) {
    if !clock.is_changed() {
        return;
    }
    let dir = sun_direction(clock.hours, clock.day_of_year, LATITUDE_DEG);
    for (mut t, mut light) in &mut sun {
        let towards = Vec3::from_array(convert::position(dir));
        *t = Transform::from_translation(towards).looking_at(Vec3::ZERO, Vec3::Y);
        light.illuminance = sun_illuminance(dir);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noon_is_up_and_morning_is_east() {
        let noon = sun_direction(12.0, 80, 0.0);
        assert!(noon[1] > 0.99, "{noon:?}");
        let six = sun_direction(6.0, 80, 0.0);
        assert!(six[0] > 0.99 && six[1].abs() < 0.02, "{six:?}");
        let eighteen = sun_direction(18.0, 80, 0.0);
        assert!(eighteen[0] < -0.99, "{eighteen:?}");
        assert_eq!(sun_illuminance(sun_direction(0.0, 80, 0.0)), 0.0);
        assert_eq!(sun_illuminance(noon), NOON_LUX);
    }
}

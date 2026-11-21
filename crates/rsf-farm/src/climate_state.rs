//! `Climate`'s singleton state (Climate.cs:140-215): the prefab's `Weather` chances and presets,
//! the presets `Update` picks and blends, and its auto-properties. Breadth pass: nothing builds
//! one yet; rsf-io `climate::update` still computes the live weather from truth weather.json.

use std::collections::HashMap;

use crate::weather_preset::WeatherPreset;

/// `Climate.WeatherParameters`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WeatherParameters {
    pub clear_chance: f32,
    pub dust_chance: f32,
    pub fog_chance: f32,
    pub overcast_chance: f32,
    pub storm_chance: f32,
    pub rain_chance: f32,
}

impl Default for WeatherParameters {
    fn default() -> Self {
        Self { clear_chance: 1.0, dust_chance: 0.0, fog_chance: 0.0, overcast_chance: 0.0, storm_chance: 0.0, rain_chance: 0.0 }
    }
}

/// `SingletonComponent<Climate>.Instance`. Picked presets are indices into `weather_presets`
/// (vanilla holds the asset reference; `None` = a null pick).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Climate {
    pub weather: WeatherParameters,
    pub weather_presets: Vec<WeatherPreset>,
    pub deep_sea_calm_weather: Option<WeatherPreset>,
    pub deep_sea_wipe_weather: Option<WeatherPreset>,
    pub deep_sea_portal_weather: Option<WeatherPreset>,
    weather_state_blend: f32,
    weather_seed_previous: u32,
    weather_seed_target: u32,
    weather_seed_next: u32,
    pub rain_grace_start_ticks: i64,
    weather_state_previous: Option<usize>,
    weather_state_target: Option<usize>,
    weather_state_next: Option<usize>,
    deep_sea_weather_state: WeatherPreset,
    weather_state: WeatherPreset,
    weather_clamps_min: WeatherPreset,
    weather_clamps_max: WeatherPreset,
    weather_overrides: WeatherPreset,
    /// `presetLookup`, by `WeatherPresetType`.
    preset_lookup: Option<HashMap<i32, Vec<usize>>>,
}

impl Climate {
    /// port: Climate.Awake — the five state presets, created and reset. `Overrides`
    /// (`LegacyWeatherState` over `WeatherOverrides`) is not modelled.
    pub fn awake(weather: WeatherParameters, weather_presets: Vec<WeatherPreset>) -> Self {
        Self {
            weather,
            weather_presets,
            deep_sea_weather_state: WeatherPreset::reset_instance(),
            weather_state: WeatherPreset::reset_instance(),
            weather_clamps_min: WeatherPreset::reset_instance(),
            weather_clamps_max: WeatherPreset::reset_instance(),
            weather_overrides: WeatherPreset::reset_instance(),
            ..Self::default()
        }
    }

    /// port: Climate.CacheWeatherPresets — `WeatherPresets.Where(x => x.Type == type)`, in list order.
    pub fn cache_weather_presets(&self, kind: i32) -> Vec<usize> {
        (0..self.weather_presets.len()).filter(|&i| self.weather_presets[i].kind == kind).collect()
    }

    /// `GetWeatherPreset(seed, type)`'s lookup half: `presetLookup[type]`, cached on first use.
    pub fn presets_of(&mut self, kind: i32) -> &[usize] {
        if !self.preset_lookup.as_ref().is_some_and(|l| l.contains_key(&kind)) {
            let v = self.cache_weather_presets(kind);
            self.preset_lookup.get_or_insert_with(HashMap::new).insert(kind, v);
        }
        &self.preset_lookup.as_ref().expect("inserted above")[&kind]
    }

    fn preset(&self, i: Option<usize>) -> Option<&WeatherPreset> {
        i.and_then(|i| self.weather_presets.get(i))
    }

    /// port: Climate.get_WeatherStateBlend
    pub fn weather_state_blend(&self) -> f32 {
        self.weather_state_blend
    }

    /// port: Climate.set_WeatherStateBlend
    pub fn set_weather_state_blend(&mut self, v: f32) {
        self.weather_state_blend = v;
    }

    /// `WeatherSeedPrevious`.
    pub fn weather_seed_previous(&self) -> u32 {
        self.weather_seed_previous
    }

    /// port: Climate.set_WeatherSeedPrevious
    pub fn set_weather_seed_previous(&mut self, v: u32) {
        self.weather_seed_previous = v;
    }

    /// `WeatherSeedTarget`.
    pub fn weather_seed_target(&self) -> u32 {
        self.weather_seed_target
    }

    /// port: Climate.set_WeatherSeedTarget
    pub fn set_weather_seed_target(&mut self, v: u32) {
        self.weather_seed_target = v;
    }

    /// `WeatherSeedNext`.
    pub fn weather_seed_next(&self) -> u32 {
        self.weather_seed_next
    }

    /// port: Climate.set_WeatherSeedNext
    pub fn set_weather_seed_next(&mut self, v: u32) {
        self.weather_seed_next = v;
    }

    /// port: Climate.get_RainGraceStartTicks
    pub fn rain_grace_start_ticks(&self) -> i64 {
        self.rain_grace_start_ticks
    }

    /// port: Climate.get_WeatherStatePrevious
    pub fn weather_state_previous(&self) -> Option<&WeatherPreset> {
        self.preset(self.weather_state_previous)
    }

    /// port: Climate.set_WeatherStatePrevious
    pub fn set_weather_state_previous(&mut self, v: Option<usize>) {
        self.weather_state_previous = v;
    }

    /// port: Climate.get_WeatherStateTarget
    pub fn weather_state_target(&self) -> Option<&WeatherPreset> {
        self.preset(self.weather_state_target)
    }

    /// port: Climate.set_WeatherStateTarget
    pub fn set_weather_state_target(&mut self, v: Option<usize>) {
        self.weather_state_target = v;
    }

    /// port: Climate.get_WeatherStateNext
    pub fn weather_state_next(&self) -> Option<&WeatherPreset> {
        self.preset(self.weather_state_next)
    }

    /// port: Climate.set_WeatherStateNext
    pub fn set_weather_state_next(&mut self, v: Option<usize>) {
        self.weather_state_next = v;
    }

    /// port: Climate.get_DeepSeaWeatherState
    pub fn deep_sea_weather_state(&self) -> &WeatherPreset {
        &self.deep_sea_weather_state
    }

    /// port: Climate.get_WeatherState
    pub fn weather_state(&self) -> &WeatherPreset {
        &self.weather_state
    }

    /// `WeatherState` for `Fade`/`Override` to write.
    pub fn weather_state_mut(&mut self) -> &mut WeatherPreset {
        &mut self.weather_state
    }

    /// port: Climate.get_WeatherClampsMin
    pub fn weather_clamps_min(&self) -> &WeatherPreset {
        &self.weather_clamps_min
    }

    /// `WeatherClampsMax`.
    pub fn weather_clamps_max(&self) -> &WeatherPreset {
        &self.weather_clamps_max
    }

    /// port: Climate.get_WeatherOverrides
    pub fn weather_overrides(&self) -> &WeatherPreset {
        &self.weather_overrides
    }

    /// `WeatherOverrides` for the `weather.*` setters.
    pub fn weather_overrides_mut(&mut self) -> &mut WeatherPreset {
        &mut self.weather_overrides
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(kind: i32) -> WeatherPreset {
        WeatherPreset { kind, ..WeatherPreset::default() }
    }

    #[test]
    fn awake_resets_state_and_caches_presets_by_type() {
        let mut c = Climate::awake(WeatherParameters::default(), vec![of(0), of(3), of(0)]);
        assert_eq!(c.weather_overrides().wind, -1.0);
        assert_eq!(c.weather_overrides().arid_fog_mults.fog_ramp_end_dist, -1.0);
        assert_eq!(c.weather_overrides().override_cloud_config, -1);
        assert_eq!(c.presets_of(0), [0, 2]);
        assert!(c.presets_of(5).is_empty());
        c.set_weather_state_previous(Some(1));
        assert_eq!(c.weather_state_previous().map(|p| p.kind), Some(3));
        assert!(c.weather_state_target().is_none());
    }

    #[test]
    fn set_keeps_type_and_jungle_mults() {
        let mut a = of(2);
        let mut b = WeatherPreset::reset_instance();
        b.kind = 4;
        a.set(&b);
        assert_eq!((a.kind, a.wind, a.jungle_fog_mults.light_boost_mult, a.arid_fog_mults.light_boost_mult), (2, -1.0, 1.0, -1.0));
    }
}

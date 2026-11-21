//! `WeatherPreset`'s scalar fields (WeatherPreset.cs), the part `Climate` and `ConVar.Weather`
//! read. The cloud-config arrays (`VolumeCloudsConfigs` …) are client assets, not modelled.

/// `WeatherPreset.BiomeFogMults`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BiomeFogMults {
    pub ambient_intensity_mult: f32,
    pub light_boost_mult: f32,
    pub fog_ramp_start_dist: f32,
    pub fog_ramp_end_dist: f32,
}

impl BiomeFogMults {
    /// port: WeatherPreset.BiomeFogMults.Reset
    pub fn reset(&mut self) {
        self.ambient_intensity_mult = -1.0;
        self.light_boost_mult = -1.0;
        self.fog_ramp_start_dist = -1.0;
        self.fog_ramp_end_dist = -1.0;
    }

    /// port: WeatherPreset.BiomeFogMults.Default
    pub fn default_mults() -> Self {
        Self { ambient_intensity_mult: 1.0, light_boost_mult: 1.0, fog_ramp_start_dist: 0.0, fog_ramp_end_dist: 0.0001 }
    }
}

/// The `TOD_AtmosphereParameters` fields `WeatherPreset.Reset` writes.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Atmosphere {
    pub rayleigh_multiplier: f32,
    pub mie_multiplier: f32,
    pub brightness: f32,
    pub contrast: f32,
    pub directionality: f32,
    pub fogginess: f32,
    pub night_contrast: f32,
    pub night_brightness: f32,
}

/// The `TOD_CloudParameters` fields `WeatherPreset.Reset` writes.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Clouds {
    pub size: f32,
    pub opacity: f32,
    pub coverage: f32,
    pub sharpness: f32,
    pub coloring: f32,
    pub attenuation: f32,
    pub saturation: f32,
    pub scattering: f32,
    pub brightness: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WeatherPreset {
    /// `WeatherPresetType` (Clear = 0 …).
    pub kind: i32,
    pub wind: f32,
    pub rain: f32,
    pub thunder: f32,
    pub rainbow: f32,
    pub atmosphere: Atmosphere,
    pub clouds: Clouds,
    pub ambient_light_multiplier: f32,
    pub directional_light_multiplier: f32,
    pub reflection_multiplier: f32,
    pub sun_mesh_brightness_multiplier: f32,
    pub moon_mesh_brightness_multiplier: f32,
    pub fog_multiplier: f32,
    pub biome_fog_distance_curve: f32,
    pub biome_fog_ambient_saturation_mult: f32,
    pub atmosphere_fog_height_falloff: f32,
    pub atmosphere_fog_ramp_start_distance: f32,
    pub atmosphere_fog_ramp_end_distance: f32,
    pub ocean_scale: f32,
    pub arid_fog_mults: BiomeFogMults,
    pub temperate_fog_mults: BiomeFogMults,
    pub tundra_fog_mults: BiomeFogMults,
    pub arctic_fog_mults: BiomeFogMults,
    pub jungle_fog_mults: BiomeFogMults,
    pub volume_clouds_sun_color_scale: f32,
    pub volume_clouds_moon_color_scale: f32,
    pub volume_clouds_atmospheric_haze: f32,
    pub volume_clouds_sky_occlusion: f32,
    pub override_cloud_config: i32,
}

impl Default for WeatherPreset {
    /// The field initializers (`ScriptableObject.CreateInstance` before any `Reset`).
    fn default() -> Self {
        let m = BiomeFogMults::default_mults();
        Self {
            kind: 0,
            wind: 0.0,
            rain: 0.0,
            thunder: 0.0,
            rainbow: 0.0,
            // TODO(exact): TOD_AtmosphereParameters / TOD_CloudParameters initializers (not in the decompile).
            atmosphere: Atmosphere::default(),
            clouds: Clouds::default(),
            ambient_light_multiplier: 1.0,
            directional_light_multiplier: 1.0,
            reflection_multiplier: 1.0,
            sun_mesh_brightness_multiplier: 1.0,
            moon_mesh_brightness_multiplier: 1.0,
            fog_multiplier: 5.0,
            biome_fog_distance_curve: 1.0,
            biome_fog_ambient_saturation_mult: 1.0,
            atmosphere_fog_height_falloff: 0.0,
            atmosphere_fog_ramp_start_distance: 0.0,
            atmosphere_fog_ramp_end_distance: 0.0001,
            ocean_scale: 0.0,
            arid_fog_mults: m,
            temperate_fog_mults: m,
            tundra_fog_mults: m,
            arctic_fog_mults: m,
            jungle_fog_mults: m,
            volume_clouds_sun_color_scale: -1.0,
            volume_clouds_moon_color_scale: -1.0,
            volume_clouds_atmospheric_haze: -1.0,
            volume_clouds_sky_occlusion: -1.0,
            override_cloud_config: -1,
        }
    }
}

impl WeatherPreset {
    /// port: WeatherPreset.Reset — `kind` is kept, as vanilla's `Type`.
    pub fn reset(&mut self) {
        self.wind = -1.0;
        self.rain = -1.0;
        self.thunder = -1.0;
        self.rainbow = -1.0;
        self.atmosphere = Atmosphere { rayleigh_multiplier: -1.0, mie_multiplier: -1.0, brightness: -1.0, contrast: -1.0, directionality: -1.0, fogginess: -1.0, night_contrast: -1.0, night_brightness: -1.0 };
        self.clouds = Clouds { size: -1.0, opacity: -1.0, coverage: -1.0, sharpness: -1.0, coloring: -1.0, attenuation: -1.0, saturation: -1.0, scattering: -1.0, brightness: -1.0 };
        self.ambient_light_multiplier = -1.0;
        self.directional_light_multiplier = -1.0;
        self.reflection_multiplier = -1.0;
        self.sun_mesh_brightness_multiplier = -1.0;
        self.moon_mesh_brightness_multiplier = -1.0;
        self.fog_multiplier = -1.0;
        self.ocean_scale = -1.0;
        self.volume_clouds_sun_color_scale = -1.0;
        self.volume_clouds_moon_color_scale = -1.0;
        self.volume_clouds_sky_occlusion = -1.0;
        self.volume_clouds_atmospheric_haze = -1.0;
        self.biome_fog_distance_curve = -1.0;
        self.biome_fog_ambient_saturation_mult = -1.0;
        self.atmosphere_fog_height_falloff = -1.0;
        self.atmosphere_fog_ramp_start_distance = -1.0;
        self.atmosphere_fog_ramp_end_distance = -1.0;
        self.arid_fog_mults.reset();
        self.temperate_fog_mults.reset();
        self.tundra_fog_mults.reset();
        self.arctic_fog_mults.reset();
        self.jungle_fog_mults.reset();
        self.override_cloud_config = -1;
    }

    /// `CreateInstance` + `Reset`, as `Climate.Awake` makes its state presets.
    pub fn reset_instance() -> Self {
        let mut p = Self::default();
        p.reset();
        p
    }

    /// port: WeatherPreset.Set — vanilla copies every field but `Type`, the clouds arrays and
    /// `JungleFogMults`.
    pub fn set(&mut self, other: &WeatherPreset) {
        let (kind, jungle) = (self.kind, self.jungle_fog_mults);
        *self = *other;
        self.kind = kind;
        self.jungle_fog_mults = jungle;
    }
}

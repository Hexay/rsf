//! `inputs.json`: what we fed the frame's lighting, sky and post, keyed by the vanilla global it
//! stands for (Unity world axes, colours as uploaded, 4 floats each), so the oracle's inputs diff can
//! line them up with a capture's constant buffers. `rsf.*` keys have no single vanilla global.

use crate::convert;
use crate::fidelity_mode::Fidelity;
use crate::fidelity_mode::sun::SunClock;
use crate::lighting::exposure::AutoExposure;
use crate::lighting::post::RustPost;
use crate::lighting::{ambient_linear, gamma_to_linear, sun_linear};
use crate::sky::SkyNow;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use std::collections::BTreeMap;
use std::path::Path;

#[derive(SystemParam)]
pub struct FrameInputs<'w, 's> {
    sky: Option<Res<'w, SkyNow>>,
    exposure: Option<Res<'w, AutoExposure>>,
    fidelity: Res<'w, Fidelity>,
    camera: Query<'w, 's, (&'static GlobalTransform, &'static Projection), With<Camera3d>>,
    post: Query<'w, 's, &'static RustPost, With<Camera3d>>,
    #[cfg(feature = "clouds")]
    clouds: Option<Res<'w, crate::sky::clouds::CloudGlobals>>,
}

fn v3(v: [f32; 3], w: f32) -> [f32; 4] {
    [v[0], v[1], v[2], w]
}

fn s(x: f32) -> [f32; 4] {
    [x, 0.0, 0.0, 0.0]
}

impl FrameInputs<'_, '_> {
    /// `clock` is passed in: the capture systems hold it mutably.
    pub fn values(&self, clock: &SunClock) -> BTreeMap<&'static str, [f32; 4]> {
        let mut m = BTreeMap::new();
        m.insert("rsf.time_hours", s(clock.hours));
        m.insert("rsf.day_of_year", s(clock.day_of_year as f32));
        m.insert("rsf.fov_v", s(self.fidelity.rendered_fov()));
        if let Ok((t, proj)) = self.camera.single() {
            m.insert(
                "_WorldSpaceCameraPos",
                v3(convert::position(t.translation().to_array()), 1.0),
            );
            if let Projection::Perspective(p) = proj {
                // Bevy: reversed-Z with an infinite far plane, depth = near / view distance.
                m.insert("rsf.near", s(p.near));
                // Our sky is a dome mesh that writes depth. Depth holds view-axis distance, so
                // the sphere comes closest at the frame corners: anything beyond that is sky.
                let corner = (p.fov * 0.5).tan() * (1.0 + p.aspect_ratio * p.aspect_ratio).sqrt();
                let radius = p.far * crate::sky::dome::DOME_FAR_FRACTION;
                m.insert(
                    "rsf.sky_m",
                    s(radius / (1.0 + corner * corner).sqrt() * 0.99),
                );
            }
        }
        if let Some(ae) = &self.exposure {
            m.insert("rsf.exposure", s(ae.exposure));
            m.insert("rsf.post_exposure", s(ae.settings.post_exposure));
        }
        if let Ok(p) = self.post.single() {
            grading(&mut m, p);
        }
        let Some(now) = &self.sky else { return m };
        let f = &now.frame;
        m.insert("_WorldSpaceLightPos0", v3(f.light_dir, 0.0));
        m.insert("_LightColor0", v3(sun_linear(f), 1.0));
        // The light as a capture shows `_LightColor0`: Unity's finalColor, w = intensity.
        let final_color = f.light_color.map(|c| gamma_to_linear(c * f.light_intensity));
        m.insert("rsf.light_final", v3(final_color, f.light_intensity));
        let a = ambient_linear(f);
        // A flat ambient is SH band 0 only: Unity's SHAr/g/b.w hold it.
        m.insert("ambient_SHAr", [0.0, 0.0, 0.0, a[0]]);
        m.insert("ambient_SHAg", [0.0, 0.0, 0.0, a[1]]);
        m.insert("ambient_SHAb", [0.0, 0.0, 0.0, a[2]]);
        m.insert("TOD_SunDirection", v3(f.sun_dir, 0.0));
        m.insert("TOD_MoonDirection", v3(f.moon_dir, 0.0));
        m.insert("TOD_LightDirection", v3(f.light_dir, 0.0));
        // Raw like every TOD global (the runtime trace uploads the gamma colour).
        m.insert("TOD_AmbientColor", v3(f.ambient_color, 1.0));
        m.insert(
            "global_SkyReflection_HDR",
            [gamma_to_linear(f.reflection_intensity), 1.0, 0.0, 0.0],
        );
        m.insert("TOD_FogColor", v3(f.fog_color, 1.0));
        m.insert("TOD_SunMeshColor", v3(f.sun_mesh_color, 1.0));
        m.insert("TOD_SunMeshBrightness", s(f.sun_mesh_brightness));
        m.insert("TOD_CloudColor", v3(f.cloud_color, 1.0));
        let sc = &f.scatter;
        m.insert("TOD_SunSkyColor", v3(sc.sun_sky, 1.0));
        m.insert("TOD_MoonSkyColor", v3(sc.moon_sky, 1.0));
        m.insert("TOD_GroundColor", v3(sc.ground, 1.0));
        m.insert("TOD_Fogginess", s(sc.fogginess));
        m.insert("TOD_Brightness", s(sc.brightness));
        m.insert("TOD_Contrast", s(sc.contrast));
        m.insert("TOD_NightBrightness", s(sc.night_brightness));
        m.insert("TOD_NightContrast", s(sc.night_contrast));
        m.insert("TOD_MoonHaloPower", s(sc.moon_halo_power));
        m.insert("TOD_kBetaMie", v3(sc.k.beta_mie, 0.0));
        m.insert("TOD_kSun", sc.k.k_sun);
        m.insert("TOD_k4PI", sc.k.k_4pi);
        m.insert("TOD_kRadius", crate::sky::scatter::RADIUS);
        m.insert("TOD_kScale", crate::sky::scatter::SCALE);
        m.insert("TOD_LocalSunDirection", v3(sc.sun, 0.0));
        m.insert("TOD_LocalMoonDirection", v3(sc.moon, 0.0));
        m.insert("TOD_MoonHaloColor", v3(sc.moon_halo, 1.0));
        m
    }
}

/// Our post uniform under the names of RRP's colour-grading LUT globals (`Post FX Stack`
/// "Color Grading Custom"), so the reference bakes vanilla's LUT from our volume blend.
fn grading(m: &mut BTreeMap<&'static str, [f32; 4]>, p: &RustPost) {
    let e = p.exposure;
    m.insert("_ColorAdjustments", [e.y, e.z, 0.0, e.w]);
    for (k, v) in [
        ("_WhiteBalance", p.wb_lms),
        ("_Lift", p.lift),
        ("_InvGamma", p.inv_gamma),
        ("_Gain", p.gain),
        ("_CustomToneCurve", p.curve),
        ("_ToeSegmentA", p.toe_a),
        ("_ToeSegmentB", p.toe_b),
        ("_MidSegmentA", p.mid_a),
        ("_MidSegmentB", p.mid_b),
        ("_ShoSegmentA", p.shoulder_a),
        ("_ShoSegmentB", p.shoulder_b),
    ] {
        m.insert(k, v.to_array());
    }
}

/// Face size of `sky_cube.exr`: the client's reflection probe.
const SKY_CUBE_FACE: u32 = crate::sky::envmap::VANILLA_PROBE_FACE as u32; // as-ok: render

impl FrameInputs<'_, '_> {
    /// [`Self::values`] plus this frame's cloud globals (`sky::clouds::globals` keys).
    pub fn all(&self, clock: &SunClock) -> BTreeMap<String, [f32; 4]> {
        let mut all: BTreeMap<String, [f32; 4]> =
            self.values(clock).into_iter().map(|(k, v)| (k.to_string(), v)).collect();
        if let Some(c) = self.cloud_globals() {
            all.extend(c.iter().map(|(k, v)| (k.clone(), *v)));
        }
        all
    }

    /// This frame's cloud globals; None without the clouds feature or before they evaluate.
    pub fn cloud_globals(&self) -> Option<&BTreeMap<String, [f32; 4]>> {
        #[cfg(feature = "clouds")]
        return self.clouds.as_ref().map(|c| &c.0).filter(|g| !g.is_empty());
        #[cfg(not(feature = "clouds"))]
        None
    }

    pub fn sky(&self) -> Option<&SkyNow> {
        self.sky.as_deref()
    }
}

/// `inputs.json`, plus `sky_cube.exr`: our sky reflection cubemap in Unity axes, D3D face order,
/// faces stacked top to bottom (the reference renderer's `global_SkyReflection`).
pub fn write_inputs(dir: &Path, inputs: &FrameInputs, clock: &SunClock) {
    let path = dir.join("inputs.json");
    let json = serde_json::to_string_pretty(&inputs.all(clock)).unwrap_or_default();
    let res = std::fs::create_dir_all(dir).and_then(|()| std::fs::write(&path, json));
    if let Err(e) = res {
        warn!("fidelity: {}: {e}", path.display());
    }
    let Some(now) = &inputs.sky else { return };
    let texels = crate::sky::envmap::unity_texels(&now.frame, SKY_CUBE_FACE);
    let px: Vec<[f32; 4]> = texels.as_chunks::<4>().0.to_vec();
    let path = dir.join("sky_cube.exr");
    if let Err(e) = fidelity::exr::write_rgba(&path, SKY_CUBE_FACE, SKY_CUBE_FACE * 6, &px) {
        warn!("fidelity: {}: {e}", path.display());
    }
}

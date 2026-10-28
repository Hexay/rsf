//! The install's ocean, read once on a rayon thread: the procedural map scene's `WaterSystem`
//! names the ocean material and its `OceanSettings` (octave scales, displacement ranges, shore
//! and depth attenuation, one `OceanSpectrumSettings` per Beaufort step with the mainland
//! `MaterialSettings` colours). The baked wave frames come from StreamingAssets.

use super::sim::OceanSim;
use crate::assets::AssetDb;
use crate::material::srgb_to_linear;
use crate::texture;
use bevy::image::Image;
use rsf_assets::object::Value;
use rsf_assets::serialized::CLASS_MONOBEHAVIOUR;
use rsf_assets::typed::{Material, Texture2D};
use rsf_assets::upload::{self, Role};
use rsf_assets::{Located, SectionId, behaviour, install};
use std::path::PathBuf;
use std::time::Instant;

const SCENE: &str = "BuildPlayer-Procedural Map";

/// One Beaufort step's mainland look; colours as authored (gamma) until `linear`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct OceanLook {
    pub color: [f32; 4],
    pub spec: [f32; 3],
    pub smoothness: f32,
    pub foam_amount: f32,
    pub foam_scale: f32,
    pub foam_color: [f32; 4],
    pub base_foam_color: [f32; 4],
}

fn mix<const N: usize>(a: [f32; N], b: [f32; N], t: f32) -> [f32; N] {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

impl OceanLook {
    pub fn lerp(&self, o: &Self, t: f32) -> Self {
        let f = |a: f32, b: f32| a + (b - a) * t;
        Self {
            color: mix(self.color, o.color, t),
            spec: mix(self.spec, o.spec, t),
            smoothness: f(self.smoothness, o.smoothness),
            foam_amount: f(self.foam_amount, o.foam_amount),
            foam_scale: f(self.foam_scale, o.foam_scale),
            foam_color: mix(self.foam_color, o.foam_color, t),
            base_foam_color: mix(self.base_foam_color, o.base_foam_color, t),
        }
    }

    /// The look as Unity uploads it (`Color`s linearised, alpha untouched).
    pub fn linear(&self) -> Self {
        let c = |[r, g, b, a]: [f32; 4]| [srgb_to_linear(r), srgb_to_linear(g), srgb_to_linear(b), a];
        Self {
            color: c(self.color),
            spec: self.spec.map(srgb_to_linear),
            foam_color: c(self.foam_color),
            base_foam_color: c(self.base_foam_color),
            ..*self
        }
    }
}

pub struct OceanSettings {
    pub name: String,
    pub octave_scales: [f32; 3],
    pub distance_atten: f32,
    pub depth_atten: f32,
    /// (Beaufort, mainland look) per spectrum, in the settings' order.
    pub spectra: Vec<(f32, OceanLook)>,
}

#[derive(Default)]
pub struct OceanImages {
    pub normals1: Option<Image>,
    pub normals2: Option<Image>,
    pub foam: Option<Image>,
    pub ramp: Option<Image>,
}

pub struct OceanAssets {
    pub settings: OceanSettings,
    pub material: Material<'static>,
    /// Where the material lives in the install (pass dumps name it for the reference).
    pub material_key: fidelity::drawlist::AssetKey,
    pub images: OceanImages,
    pub sim: Option<OceanSim>,
    pub summary: String,
}

fn float(v: &Value<'_>, path: &str) -> Option<f32> {
    v.path(path).and_then(Value::as_f64).map(|f| f as f32)
}

fn color(v: &Value<'_>, name: &str) -> Option<[f32; 4]> {
    let c = v.get(name)?;
    let [r, g, b, a] = ["r", "g", "b", "a"].map(|k| float(c, k));
    Some([r?, g?, b?, a?])
}

fn look(m: &Value<'_>) -> Option<OceanLook> {
    let [sr, sg, sb, _] = color(m, "specColor")?;
    Some(OceanLook {
        color: color(m, "color")?,
        spec: [sr, sg, sb],
        smoothness: float(m, "smoothness")?,
        foam_amount: float(m, "foamAmount")?,
        foam_scale: float(m, "foamScale")?,
        foam_color: color(m, "foamColor")?,
        base_foam_color: color(m, "baseFoamColor")?,
    })
}

fn follow(db: AssetDb, from: SectionId, v: Option<&Value<'_>>) -> Option<Located<'static>> {
    db.res.resolve(from, v?.as_asset_ref()?).ok().flatten()
}

/// The scene section and the fields of its `WaterSystem`.
fn water_system(db: AssetDb) -> Option<(SectionId, Value<'static>)> {
    let id = db.res.ids().find(|&id| db.res.name(id) == SCENE)?;
    let s = db.res.section(id).ok()?;
    let at = s.sf.objects
        .iter()
        .filter(|o| o.class_id == CLASS_MONOBEHAVIOUR)
        .map(|object| Located { section: id, object })
        .find(|&at| matches!(behaviour::behaviour(db.res, at), Ok(Some(b)) if b.script == "WaterSystem"))?;
    Some((id, behaviour::fields(db.res, at).ok()?))
}

fn read_settings(db: AssetDb, at: Located<'static>) -> Result<OceanSettings, String> {
    let v = behaviour::fields(db.res, at).map_err(|e| e.to_string())?;
    let octaves = v.get("octaveScales").and_then(Value::as_array).unwrap_or_default();
    let octave = |i: usize| octaves.get(i).and_then(Value::as_f64).map(|f| f as f32);
    let mut spectra = Vec::new();
    for r in v.get("spectrumSettings").and_then(Value::as_array).unwrap_or_default() {
        let s = follow(db, at.section, Some(r)).ok_or("spectrum unresolved")?;
        let sv = behaviour::fields(db.res, s).map_err(|e| e.to_string())?;
        let mainland = sv.get("mainlandMaterial").and_then(look).ok_or("mainlandMaterial unreadable")?;
        spectra.push((float(&sv, "beaufort").unwrap_or(0.0), mainland));
    }
    Ok(OceanSettings {
        name: v.get("m_Name").and_then(Value::as_str).unwrap_or("ocean_settings").into(),
        octave_scales: [
            octave(0).ok_or("no octaveScales")?,
            octave(1).unwrap_or(73.0),
            octave(2).unwrap_or(8.0),
        ],
        distance_atten: float(&v, "distanceAttenuationFactor").unwrap_or(250.0),
        depth_atten: float(&v, "depthAttenuationFactor").unwrap_or(15.0),
        spectra,
    })
}

fn image(db: AssetDb, m: &Material<'_>, from: SectionId, slot: &str, role: Role) -> Option<Image> {
    let at = db.res.resolve(from, m.texture(slot)?.texture).ok()??;
    let t: Texture2D = db.res.typed(at).ok()?;
    upload::texture2d(&t, db.res.bundle(at.section), role).ok().map(texture::to_image)
}

/// `RustClient_Data/StreamingAssets/<name>.physicsdata.dat` next to the Steam install's bundles.
fn physics_path(name: &str) -> Option<PathBuf> {
    let root = install::client_bundles()?.parent()?.to_path_buf();
    Some(root.join("RustClient_Data/StreamingAssets").join(format!("{name}.physicsdata.dat")))
}

pub fn load_ocean(db: AssetDb) -> Result<OceanAssets, String> {
    let t = Instant::now();
    let (scene, ws) = water_system(db).ok_or(format!("no WaterSystem in {SCENE}"))?;
    let settings_at = follow(db, scene, ws.get("oceanSettings")).ok_or("oceanSettings unresolved")?;
    let settings = read_settings(db, settings_at)?;
    let mat_at = follow(db, scene, ws.get("oceanMaterial")).ok_or("oceanMaterial unresolved")?;
    let material: Material<'static> = db.res.typed(mat_at).map_err(|e| e.to_string())?;
    let from = mat_at.section;
    let images = OceanImages {
        normals1: image(db, &material, from, "_FallbackNormals1", Role::Normal),
        normals2: image(db, &material, from, "_FallbackNormals2", Role::Normal),
        foam: image(db, &material, from, "_FoamTex", Role::Color),
        ramp: image(db, &material, from, "_FoamRamp", Role::Color),
    };
    let path = physics_path(&settings.name);
    let sim = path.as_ref().and_then(|p| std::fs::read(p).ok()).and_then(|b| {
        let beauforts = settings.spectra.iter().map(|s| s.0).collect();
        OceanSim::from_bytes(&b, beauforts, settings.octave_scales[0])
    });
    let summary = format!(
        "ocean: material {} + {} ({} spectra, octaves {:?}); waves {} in {:.2}s",
        material.name,
        settings.name,
        settings.spectra.len(),
        settings.octave_scales,
        match (&sim, &path) {
            (Some(_), Some(p)) => format!("from {}", p.display()),
            (None, Some(p)) => format!("MISSING ({} unreadable or wrong size): flat", p.display()),
            _ => "MISSING (no Steam install): flat".into(),
        },
        t.elapsed().as_secs_f64()
    );
    Ok(OceanAssets {
        settings,
        material,
        material_key: fidelity::drawlist::AssetKey {
            cab: db.res.name(from).to_string(),
            path_id: mat_at.object.path_id,
        },
        images,
        sim,
        summary,
    })
}

//! Vanilla's ocean in the reference: the drawlist's ocean material (`Nature/Water/Ocean`) at
//! water.quality 1, reflections 0 (the user's client.cfg), tessellated: pass
//! WATER_DEPTH_NORMALS (surface normal + "in front of the scene" flag, into its own depth), then
//! FORWARD, which composites the lit surface, foam and the refracted frame behind it over the
//! lit opaque frame + sky, as the client's water renderer does after the opaque passes. Waves,
//! shore map and grid are rsf-game's (`data`); globals the client's water code sets: `globals`.

mod data;
mod globals;
mod program;

use super::bind::{self, View};
use super::camera::CameraMats;
use super::material::Ctx;
use super::texcache;
use crate::assets::{self, FoundMaterial, FullShader, Res};
use crate::d3d::pipeline::Geometry;
use crate::d3d::scene::SceneTargets;
use crate::d3d::tess::{self, ColorTarget, Depth, PatchTargets, TessBindings};
use crate::scene::{Image, Target};
use crate::values;
use fidelity::drawlist::{DrawList, Ocean};
use globals::Overrides;
use program::TessPass;
use rsf_assets::shader::params::{CBuffer, Layout, TextureSlot};
use rsf_assets::shader::program::Blob;
use rsf_assets::typed::TextureSettings;
use std::collections::{BTreeSet, HashMap};
use std::path::Path;

const KEYWORDS: [&str; 1] = ["_WATER_QUALITY_MEDIUM"];

type Views = HashMap<String, (View, Option<TextureSettings>)>;

pub struct OceanFrames {
    /// The frame with the ocean composited (render-texture rows).
    pub frame: Target,
    /// `_WaterSurfaceTexture`: normal * 0.5 + 0.5, a = water in front of the scene.
    pub surface: Target,
}

/// Inputs shared by both passes.
struct Scene<'a, 'm> {
    material: &'a FoundMaterial<'m>,
    shader: &'a FullShader<'m>,
    overrides: Overrides,
    views: Views,
}

fn upload(c: &mut Ctx<'_, '_>, views: &mut Views, name: &str, img: &Image) -> Res<()> {
    let l = texcache::upload(c.dx, img)?;
    views.insert(name.into(), (l.view, img.settings));
    Ok(())
}

/// The terrain frame of the dumped shore map (the shore texture covers the whole terrain).
fn terrain_globals(o: &Ocean, g: &mut Overrides) {
    let (s, n) = (o.terrain_size, o.shore_size as f32);
    g.insert("Terrain_Position".into(), vec![[-s / 2.0, 0.0, -s / 2.0, 0.0]]);
    g.insert("Terrain_Size".into(), vec![[s, 1.0, s, 0.0]]);
    g.insert("Terrain_RcpSize".into(), vec![[1.0 / s, 1.0, 1.0 / s, 0.0]]);
    g.insert("Terrain_ShoreVector_TexelSize".into(), vec![[1.0 / n, 1.0 / n, n, n]]);
}

pub fn run(
    c: &mut Ctx<'_, '_>,
    t: &SceneTargets,
    list: &DrawList,
    dir: &Path,
    frame: &Target,
    cam: &CameraMats,
    asm: &Path,
) -> Res<Option<OceanFrames>> {
    let Some(o) = &list.ocean else { return Ok(None) };
    let id = c.res.cab(&o.material.cab).ok_or_else(|| format!("section {} missing", o.material.cab))?;
    let material = assets::material(c.res, id, o.material.path_id)?;
    let shader = assets::material_shader(c.res, &material)?;
    let blob = Blob::d3d11(&shader.full)?;
    let load = |name: &str| -> Res<TessPass> {
        let at = super::program::find_pass(&shader.meta, name)
            .ok_or_else(|| format!("{}: no pass {name}", shader.meta.name))?;
        program::load(c.dx, &shader.full, &blob, at, &KEYWORDS)
    };
    let (depth_normals, forward) = (load("WATER_DEPTH_NORMALS")?, load("FORWARD")?);
    depth_normals.write_asm(asm, "ocean-depthnormals")?;
    forward.write_asm(asm, "ocean-forward")?;

    let mut overrides = globals::overrides(o, c.globals, cam);
    terrain_globals(o, &mut overrides);
    let mut views = Views::new();
    let waves = data::waves(dir, o)?;
    let shore = data::shore(dir, o)?;
    // WATER_DEPTH_NORMALS clips the surface below the water-height map (rivers and lakes over
    // the ocean): with none, below every wave trough. Nothing disturbs the water (interaction).
    let zero = data::solid("zero", [0.0; 4]);
    const NO_WATER_HEIGHT: f32 = -1.0e4;
    for (name, img) in [
        ("_Displacement", &waves.displacement),
        ("_Derivatives", &waves.slopes),
        ("_Turbulence", &waves.folds),
        ("Terrain_ShoreVector", &shore.shore_vector),
        ("Terrain_HeightSlope", &shore.height_slope),
        ("Terrain_WaterHeight", &data::solid("water height", [NO_WATER_HEIGHT; 4])),
        ("_WaterInteractionMap", &zero),
        ("_WaterPreFogBackgroundTexture", &data::background(frame)),
    ] {
        upload(c, &mut views, name, img)?;
    }
    // The ocean's reflection probe: the sky reflection, as `unity_SpecCube0` elsewhere.
    if let Some(sky) = c.textures.globals.get("global_SkyReflection") {
        views.insert("_Water_ReflProbe".into(), (sky.view.clone(), sky.settings));
    }
    views.insert("_CameraDepthTexture".into(), (t.depth_srv.clone(), data::linear_clamp()));
    let mut scene = Scene {
        material: &material,
        shader: &shader,
        overrides,
        views,
    };

    let (w, h) = (t.width, t.height);
    let (v, i) = data::patches(o);
    let grid = Geometry::new(c.dx, &v, &i)?;
    let water_depth = tess::depth_buffer(c.dx, w, h)?;
    let surf0 = ColorTarget::new(c.dx, w, h, None)?;
    let surf1 = ColorTarget::new(c.dx, w, h, None)?;
    let b = bindings(c, &scene, &depth_normals)?;
    let out = PatchTargets {
        rtvs: &[&surf0.rtv, &surf1.rtv],
        dsv: &water_depth,
        depth: Depth::TestWrite,
        size: (w, h),
    };
    tess::draw_patches(c.dx, &depth_normals.program, &b, &grid, &out)?;

    let point = Some(TextureSettings {
        filter_mode: 0,
        ..data::linear_clamp().ok_or("settings")?
    });
    scene.views.insert("_WaterSurfaceTexture".into(), (surf1.srv.clone(), point));
    let lit = ColorTarget::new(c.dx, w, h, Some(frame))?;
    let b = bindings(c, &scene, &forward)?;
    let out = PatchTargets {
        rtvs: &[&lit.rtv],
        dsv: &water_depth,
        depth: Depth::Test,
        size: (w, h),
    };
    tess::draw_patches(c.dx, &forward.program, &b, &grid, &out)?;
    let exact = depth_normals.exact && forward.exact;
    println!(
        "reference: ocean {} ({} patches, variants {})",
        material.material.name,
        i.len() / 4,
        if exact { "exact" } else { "closest" }
    );
    let surface = surf1.read(c.dx)?;
    write_surface_png(&surface, &asm.join("ocean-surface.png"))?;
    Ok(Some(OceanFrames {
        frame: lit.read(c.dx)?,
        surface,
    }))
}

/// `_WaterSurfaceTexture` for eyeballing, top row first: the normal, black where the water is
/// behind the scene (flag 0).
fn write_surface_png(t: &Target, path: &Path) -> Res<()> {
    let (w, h) = (t.width, t.height);
    let mut img = image::RgbImage::new(w, h);
    for (i, p) in t.pixels.iter().enumerate() {
        let (x, y) = (i as u32 % w, h - 1 - i as u32 / w);
        let c = |v: f32| (v.clamp(0.0, 1.0) * p[3].clamp(0.0, 1.0) * 255.0) as u8;
        img.put_pixel(x, y, image::Rgb([c(p[0]), c(p[1]), c(p[2])]));
    }
    img.save(path)?;
    Ok(())
}

/// Every stage's constant buffers (material, then scene globals, `overrides` winning) and
/// textures (the scene's `views`, the material's, the scene-wide globals, else Unity's default).
fn bindings(c: &mut Ctx<'_, '_>, s: &Scene<'_, '_>, p: &TessPass) -> Res<TessBindings> {
    let m = &s.material.material;
    let mut tex = s.views.clone();
    let mut unbound = BTreeSet::new();
    for t in p.layouts.iter().flat_map(|l| &l.textures) {
        if tex.contains_key(&t.name) {
            continue;
        }
        let loaded = match m.texture(&t.name) {
            Some(env) => c.textures.material(c.dx, c.res, s.material.at, env),
            None => c.textures.globals.get(&t.name).cloned(),
        };
        match loaded {
            Some(l) => {
                tex.insert(t.name.clone(), (l.view, l.settings));
            }
            None => {
                unbound.insert(t.name.clone());
            }
        }
    }
    if !unbound.is_empty() {
        println!("reference: ocean textures left at Unity defaults: {unbound:?}");
    }
    let sizes: HashMap<String, (u32, u32)> = HashMap::new();
    let size_of = |n: &str| sizes.get(n).copied();
    let globals = c.globals;
    let fill = |cb: &CBuffer| {
        let (mut b, _) = values::fill_scene(cb, m, &s.shader.meta, &size_of, &|n| globals.get(n));
        for f in &cb.fields {
            if let Some(v) = s.overrides.get(&f.name) {
                values::put(&mut b, f, v);
            }
        }
        b
    };
    let default_name = |t: &TextureSlot| match s.shader.meta.prop(&t.name) {
        Some(p) => p.default_texture.clone(),
        None if t.dim == 4 => "black".into(),
        None => "white".into(),
    };
    let stage = |l: &Layout| bind::stage(c.dx, l, &fill, &|t| tex.get(&t.name).cloned(), &default_name);
    Ok([
        stage(&p.layouts[0])?,
        stage(&p.layouts[1])?,
        stage(&p.layouts[2])?,
        stage(&p.layouts[3])?,
    ])
}

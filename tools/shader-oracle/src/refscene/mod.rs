//! `reference`: renders an rsf-game pass dump's scene (`drawlist.json`, `inputs.json`,
//! `sky_cube.exr`) with the client's own shaders on D3D11 — each draw's vanilla G-buffer
//! variant into Rust's G-buffer (terrain included), RRP's indirect and directional deferred
//! lighting, TOD's sky and RRP's post chain — and writes it as an `rdc export` look-alike for
//! `fidelity passes`. README § reference.

mod analysis;
pub(crate) mod bind;
pub(crate) mod camera;
pub(crate) mod clouds;
mod export;
mod gbuffer;
pub(crate) mod globals;
mod inputs;
mod lighting;
mod material;
pub(crate) mod mesh;
mod ocean;
mod output;
mod post;
pub(crate) mod program;
mod shadow;
mod sky;
mod terrain;
mod texcache;

pub use terrain::SplatColors;

use crate::assets::{self, Res};
use crate::d3d::device;
use crate::d3d::readback::RtFormat;
use crate::d3d::scene::SceneTargets;
use camera::CameraMats;
use fidelity::drawlist::DrawList;
use globals::SceneGlobals;
use rsf_assets::Resolver;
use std::collections::HashMap;
use std::path::Path;

pub struct Args<'a> {
    /// rsf-game `<shot-dir>/passes/<scene>/`.
    pub passes: &'a Path,
    pub out: &'a Path,
    pub warp: bool,
    /// Vanilla clip planes; keep equal to `data/fidelity/passes.toml [depth]`.
    pub near: f32,
    pub far: f32,
    /// Multiplies inputs.json's sun. RRP's Lambert divides by pi where rsf-game's calibrated
    /// sun assumes Unity's built-in convention, so pi reproduces our calibrated direct light.
    pub sun_scale: f32,
    /// `--only <name>`: draw only materials with this exact shader or material name (per-family
    /// breakdowns: the depth-agreement mask drops what the missing draws uncover).
    pub only: Option<&'a str>,
    /// Upload of the base splat colours (`terrain::SplatColors`; a what-if like `--raw-color`).
    pub splat_colors: terrain::SplatColors,
    /// `--post-input ours`: post runs on our `hdr_prepost.exr` (post maths only).
    pub post_from_ours: bool,
}

/// RT0..RT3 = Rust's G-buffer (RT3 = camera colour), then indirect diffuse/specular scratch
/// (`lighting`), the RT3 snapshot taken before lighting, and the sky pass output.
const FORMATS: [RtFormat; 8] = [
    RtFormat::Rgba8Srgb,
    RtFormat::Rgba8Srgb,
    RtFormat::Rgb10A2,
    RtFormat::Rgba16f,
    RtFormat::Rgba16f,
    RtFormat::Rgba16f,
    RtFormat::Rgba16f,
    RtFormat::Rgba16f,
];
const RT3_SNAPSHOT: usize = 6;
const RT_SKY: usize = 7;

pub fn cli(a: &Args<'_>) -> Res<bool> {
    let list = DrawList::read(a.passes)?;
    let cam = list.camera.clone().ok_or("draw list has no camera")?;
    let values = inputs::values(a.passes)?;
    let mats = CameraMats::new(&cam, a.near, a.far);
    let mut globals = SceneGlobals::new(&mats, &values);
    if let Some(v) = globals.get("_LightColor") {
        let ([r, g, b, w], k) = (v[0], a.sun_scale);
        globals.set("_LightColor", vec![[r * k, g * k, b * k, w]]);
    }
    let dx = device::create(a.warp)?;
    let lib = assets::open()?;
    let res = Resolver::new(&lib);
    let rrp_data = assets::resources_assets()?;
    let names = [
        lighting::INDIRECT_SHADER,
        lighting::LIGHTING_SHADER,
        sky::SHADER,
        post::SHADER,
    ];
    let mut loose = assets::loose_shaders(&res, &rrp_data, &names)?.into_iter();
    let mut take = |name: &str| {
        loose
            .next()
            .flatten()
            .ok_or(format!("no {name} in resources.assets"))
    };
    let (indirect, lit_shader) = (take(names[0])?, take(names[1])?);
    let scattering = match take(names[2]) {
        Ok(s) => s,
        Err(_) => assets::bundle_shader(&res, sky::SHADER)?,
    };
    let post_shader = take(names[3]);
    let t = SceneTargets::new(&dx, cam.width, cam.height, &FORMATS)?;
    let mut textures = texcache::TexCache::default();
    match inputs::sky_cube(a.passes) {
        Ok(img) => {
            for name in ["global_SkyReflection", "unity_SpecCube0"] {
                textures.set_global(&dx, name, &img)?;
            }
        }
        Err(e) => eprintln!("reference: no sky reflection ({e}); black"),
    }
    // RRP's pipeline LUTs (`RustRenderPipelineSettings` textures, set by SetupPass).
    for (asset, global) in [
        ("pfgd_ggx", "global_PFGD_GGX"),
        ("EnvBrdfLut", "global_EnvBrdfLut"),
    ] {
        let img = crate::textures::from_gpu_chain(assets::loose_texture(&res, &rrp_data, asset)?);
        let (w, h) = (img.width as f32, img.height as f32);
        globals.set(&format!("{global}_TexelSize"), vec![[1.0 / w, 1.0 / h, w, h]]);
        textures.set_global(&dx, global, &img)?;
    }
    let sun_shadow = list.sun_shadow.clone();
    for (n, v) in sun_shadow.iter().flat_map(shadow::caster_globals) {
        globals.set(&n, v);
    }
    let ground = terrain::setup(&dx, &res, &list, &mut globals, &mut textures, a.splat_colors)
        .unwrap_or_else(|e| {
            eprintln!("reference: no terrain ({e})");
            None
        });
    if let Some(g) = &ground {
        println!("reference: {}", g.summary);
    }
    let mut shaders = material::Shaders::default();
    let started = std::time::Instant::now();
    let mut c = material::Ctx {
        dx: &dx,
        res: &res,
        globals: &globals,
        textures: &mut textures,
        shaders: &mut shaders,
    };
    let mut stats = gbuffer::render(&mut c, &t, &list, a.only);
    if let Some(g) = ground.as_ref().filter(|_| a.only.is_none_or(|s| s.contains("Terrain"))) {
        match terrain::draw(&mut c, &t, g) {
            Ok(name) => *stats.materials.entry(name).or_default() += 1,
            Err(e) => eprintln!("reference: terrain not drawn ({e})"),
        }
    }
    let atlas = match &sun_shadow {
        Some(s) => Some(shadow::render(&mut c, &list, s, Path::new("."), ground.as_ref())?),
        None => None,
    };
    let mut extra: HashMap<String, bind::View> = HashMap::new();
    let mut keywords: &[&str] = &[];
    if let Some((g, views, st)) = atlas {
        println!(
            "reference: sun shadow {} of {} casters drawn per cascade",
            st.drawn, st.casters
        );
        for (n, v) in g {
            globals.set(&n, v);
        }
        extra.extend(views);
        keywords = &shadow::KEYWORDS;
    }
    t.copy(&dx, 3, RT3_SNAPSHOT);
    extra.extend(textures.globals.iter().map(|(k, v)| (k.clone(), v.view.clone())));
    let asm = a.out.join("asm");
    lighting::run(&dx, &t, &indirect, &lit_shader, &globals, &extra, keywords, &asm)?;
    let clouds = clouds::run(&dx, &res, &globals, &mats).unwrap_or_else(|e| {
        eprintln!("reference: no clouds ({e})");
        None
    });
    if let Some(c) = &clouds {
        println!("reference: clouds, ambient {:?}", c.ambient);
    }
    sky::run(&dx, &t, &scattering, &globals, &mats, cam.fov_v, RT_SKY, clouds.as_ref())?;
    let rt: Vec<_> = (0..FORMATS.len()).map(|i| t.read(&dx, i)).collect::<Res<_>>()?;
    let depth = t.read_depth(&dx)?;
    let frame = sky::compose(&rt[3], &rt[RT_SKY], &depth);
    let mut oc = material::Ctx {
        dx: &dx,
        res: &res,
        globals: &globals,
        textures: &mut textures,
        shaders: &mut shaders,
    };
    let water = ocean::run(&mut oc, &t, &list, a.passes, &frame, &mats, &asm).unwrap_or_else(|e| {
        eprintln!("reference: no ocean ({e})");
        None
    });
    output::print_stats(&stats, started.elapsed().as_secs_f64(), textures.failures.len());
    let exposure = values.get("rsf.exposure").map_or(1.0, |v| v[0]);
    let post_in = match a.post_from_ours {
        true => inputs::ours_hdr(a.passes)?,
        false => water.as_ref().map_or(&frame, |w| &w.frame).clone(),
    };
    let post = post_shader.map_err(|e| e.to_string()).and_then(|sh| {
        post::run(&dx, &sh, &globals, &post_in, exposure).map_err(|e| e.to_string())
    });
    let post = match post {
        Ok((uber, lut)) => {
            let present = post::present(&uber);
            Some((uber, lut, present))
        }
        Err(e) => {
            eprintln!("reference: no post ({e})");
            None
        }
    };
    let frames = output::Frames {
        rt,
        depth,
        frame,
        post,
        water: water.map(|w| (w.frame, w.surface)),
        clouds: clouds.map(|c| [c.cloud, c.far_field, c.weather, c.shadow]),
    };
    output::write_passes(a.out, &frames)?;
    let info = output::RunInfo {
        texture_failures: textures.failures.clone(),
        ours_near: values.get("rsf.near").map_or(0.1, |v| v[0]),
        terrain: ground.as_ref().map(|g| g.summary.clone()),
    };
    output::summarize(a.out, a.passes, &mats, &frames, &stats, &info)?;
    Ok(true)
}

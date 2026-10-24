//! `reference`: renders an rsf-game pass dump's scene (`drawlist.json`, `inputs.json`,
//! `sky_cube.exr`) with the client's own shaders on D3D11 — each draw's vanilla G-buffer
//! variant into Rust's G-buffer, then RRP's indirect and directional deferred lighting — and
//! writes it as an `rdc export` look-alike for `fidelity passes`. README § reference.

mod analysis;
mod bind;
mod camera;
mod export;
mod gbuffer;
mod globals;
mod inputs;
mod lighting;
mod material;
mod mesh;
mod program;
mod shadow;
mod sky;
mod texcache;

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
        globals.set(
            &format!("{global}_TexelSize"),
            vec![[1.0 / w, 1.0 / h, w, h]],
        );
        textures.set_global(&dx, global, &img)?;
    }
    let sun_shadow = list.sun_shadow.clone();
    for (n, v) in sun_shadow.iter().flat_map(shadow::caster_globals) {
        globals.set(&n, v);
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
    let stats = gbuffer::render(&mut c, &t, &list, a.only);
    let atlas = match &sun_shadow {
        Some(s) => Some(shadow::render(&mut c, &list, s, Path::new("."))?),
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
    extra.extend(
        textures
            .globals
            .iter()
            .map(|(k, v)| (k.clone(), v.view.clone())),
    );
    lighting::run(
        &dx,
        &t,
        &indirect,
        &lit_shader,
        &globals,
        &extra,
        keywords,
        &a.out.join("asm"),
    )?;
    sky::run(&dx, &t, &scattering, &globals, &mats, cam.fov_v, RT_SKY)?;
    let rt: Vec<_> = (0..FORMATS.len())
        .map(|i| t.read(&dx, i))
        .collect::<Res<_>>()?;
    let depth = t.read_depth(&dx)?;
    let frame = sky::compose(&rt[3], &rt[RT_SKY], &depth);
    println!(
        "reference: {} of {} draws ({} with a closest variant) in {:.1}s, {} texture failures",
        stats.drawn,
        stats.draws,
        stats.inexact,
        started.elapsed().as_secs_f64(),
        textures.failures.len()
    );
    for (why, n) in &stats.skipped {
        println!("  skipped {n:>6}  {why}");
    }

    std::fs::create_dir_all(a.out)?;
    let mut w = export::Writer::new();
    w.pass(
        a.out,
        "GBuffer",
        &[
            ("rt0", "R8G8B8A8_SRGB", &rt[0]),
            ("rt1", "R8G8B8A8_SRGB", &rt[1]),
            ("rt2", "R10G10B10A2_UNORM", &rt[2]),
            ("rt3", "R16G16B16A16_FLOAT", &rt[RT3_SNAPSHOT]),
            ("depth", "D32_FLOAT", &depth),
        ],
    )?;
    w.pass(
        a.out,
        "Draw Indirect Lighting",
        &[
            (
                "rt0",
                "indirect diffuse",
                &rt[lighting::RT_INDIRECT_DIFFUSE],
            ),
            (
                "rt1",
                "indirect specular",
                &rt[lighting::RT_INDIRECT_SPECULAR],
            ),
        ],
    )?;
    w.pass(
        a.out,
        "Deferred Lighting",
        &[("rt0", "R16G16B16A16_FLOAT", &rt[3])],
    )?;
    w.pass(
        a.out,
        "Skybox (TOD Scattering)",
        &[("rt0", "R16G16B16A16_FLOAT", &frame)],
    )?;
    w.pass(
        a.out,
        "Opaque Geometry",
        &[("rt0", "R16G16B16A16_FLOAT", &frame)],
    )?;
    w.finish(a.out)?;

    let ours_near = values.get("rsf.near").map_or(0.1, |v| v[0]);
    let (lit, rt0) = (analysis::flat(&rt[3]), analysis::flat(&rt[0]));
    let (rt2, flat_depth) = (analysis::flat(&rt[2]), analysis::flat(&depth));
    let by_class = analysis::compare(&mats, [&lit, &rt0, &rt2, &flat_depth], a.passes, ours_near);
    let summary = serde_json::json!({
        "draws": stats.draws,
        "drawn": stats.drawn,
        "inexact_variant": stats.inexact,
        "skipped": stats.skipped,
        "shaders": stats.shaders,
        "materials": stats.materials,
        "texture_failures": textures.failures,
        "ours_vs_reference": by_class.as_ref().ok(),
    });
    std::fs::write(
        a.out.join("summary.json"),
        serde_json::to_string_pretty(&summary)?,
    )?;
    match by_class {
        Ok(c) => {
            println!(
                "  ours / reference luminance on shared surfaces (light accumulation vs {}):",
                c.lit_source
            );
            print_classes("", &c.lit);
            if let Some(d) = &c.diffuse {
                println!("  G-buffer diffuse (RT0) on the same pixels:");
                print_classes("diffuse ", d);
            }
        }
        Err(e) => println!("  no comparison with ours: {e}"),
    }
    println!("-> {}", a.out.join("passes.json").display());
    Ok(true)
}

fn print_classes(prefix: &str, m: &analysis::ByClass) {
    for (k, s) in m {
        println!(
            "    {prefix}{k:<9} {:>8} px  ref {:.4}  ours {:.4}  ratio {:.2}  median {:.2}",
            s.pixels, s.ref_luma, s.ours_luma, s.ratio, s.median_ratio
        );
    }
}

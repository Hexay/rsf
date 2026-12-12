//! Real passes from the client install through the whole translation. Skips (passing, with the
//! reason on stderr) without an install or vkd3d.

use rsf_assets::{Library, Resolver, install};
use rsf_shader_xlate::cache::{self, Cache};
use rsf_shader_xlate::interface::{ResourceKind, StageKind};
use rsf_shader_xlate::{Translator, find, vkd3d};
use std::error::Error;
use std::path::PathBuf;

type Res<T> = Result<T, Box<dyn Error>>;

const POST_FX: &str = "Hidden/RustRenderPipeline/Post FX Stack";
const SHARPEN_VIGNETTE: &str = "Hidden/RustRenderPipeline/SharpenAndVignette";

fn library() -> Option<Library> {
    let Some(dir) = install::client_bundles() else {
        eprintln!("skipped: no Rust client install");
        return None;
    };
    if let Err(e) = vkd3d::Vkd3d::load() {
        eprintln!("skipped: {e}");
        return None;
    }
    Library::open_dir(&dir).map_err(|e| eprintln!("skipped: {e}")).ok()
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rsf-shader-xlate-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

#[test]
fn post_passes_translate_reflect_and_cache() -> Res<()> {
    let Some(lib) = library() else { return Ok(()) };
    let res = Resolver::new(&lib);
    let files = find::loose_files()?;
    let shaders = find::loose_named(&res, &files, &[SHARPEN_VIGNETTE, POST_FX])?;
    let dir = scratch("cache");
    let translator = Translator::new(Some(Cache::at(&dir)));

    let at = find::pass_index(&shaders[0].meta, 2).ok_or("SharpenAndVignette has no pass 2")?;
    let blobs = find::pass_blobs(&shaders[0].full, at, &[])?;
    let pass = translator.pass(&blobs)?;
    assert_eq!((pass.vs.kind, pass.ps.kind), (StageKind::Vertex, StageKind::Fragment));
    assert!(pass.vs.wgsl.is_ok() && pass.ps.wgsl.is_ok(), "{:?} {:?}", pass.vs.wgsl.as_ref().err(), pass.ps.wgsl.as_ref().err());
    assert_eq!((pass.vs.group, pass.ps.group), (0, 1));
    let has = |want: fn(&ResourceKind) -> bool| pass.ps.resources.iter().any(|r| want(&r.kind));
    assert!(has(|k| matches!(k, ResourceKind::CBuffer { .. })) && has(|k| matches!(k, ResourceKind::Texture { .. })));
    let fields: Vec<&str> = pass.ps_layout.cbuffers.iter().flat_map(|c| &c.fields).map(|f| f.name.as_str()).collect();
    assert!(fields.contains(&"_Vignette_Settings") && fields.contains(&"_strength"), "{fields:?}");
    assert!(pass.ps_layout.textures.iter().any(|t| t.name == "_PostFXSource"));
    // Passthrough bindings are ranks: dense from 0.
    let ranks: Vec<u32> = pass.ps.resources.iter().map(|r| pass.ps.spirv_binding(r)).collect();
    assert_eq!(ranks, (0..pass.ps.resources.len() as u32).collect::<Vec<_>>());

    let key = cache::key(&blobs.ps.dxbc);
    assert!(dir.join(format!("{key}.spv")).exists() && dir.join(format!("{key}.g1.wgsl")).exists());
    let again = translator.pass(&blobs)?;
    assert_eq!((again.ps.wgsl, again.ps.spirv), (pass.ps.wgsl, pass.ps.spirv));

    // FXAA's NaN constant: WGSL only through `nan::hoist`.
    let at = find::find_pass(&shaders[1].meta, "FXAA").ok_or("Post FX Stack has no FXAA pass")?;
    let fxaa = translator.pass(&find::pass_blobs(&shaders[1].full, at, &[])?)?;
    assert!(fxaa.ps.wgsl.is_ok(), "{:?}", fxaa.ps.wgsl.err());
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

#[test]
fn keywords_select_different_variants() -> Res<()> {
    let Some(lib) = library() else { return Ok(()) };
    let res = Resolver::new(&lib);
    let files = find::loose_files()?;
    let shaders = find::loose_named(&res, &files, &[POST_FX])?;
    let at = find::find_pass(&shaders[0].meta, "OverlayUber").ok_or("no OverlayUber pass")?;
    let plain = find::pass_blobs(&shaders[0].full, at, &[])?;
    let bloom = find::pass_blobs(&shaders[0].full, at, &["_BLOOM_ON", "_BLOOM_LOW"])?;
    assert_ne!(cache::key(&plain.ps.dxbc), cache::key(&bloom.ps.dxbc));
    let names = |b: &find::PassBlobs| b.ps.layout.textures.iter().map(|t| t.name.clone()).collect::<Vec<_>>();
    assert!(names(&bloom).iter().any(|n| n == "_BloomTex") && !names(&plain).iter().any(|n| n == "_BloomTex"));
    Ok(())
}

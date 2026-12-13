//! `xlate-post`: vanilla's post chain (rsf-game's `post_xlate::chain`, compiled in by path) run
//! step by step twice on identical inputs: the original DXBC on D3D11 and `rsf_shader_xlate`'s
//! translation on wgpu, per backend and route. Reports per-step differences in half-float ulps.
//! docs/client/POST.md § Verification.

#[allow(dead_code)]
#[path = "../../../../crates/rsf-game/src/post_xlate/chain/mod.rs"]
pub mod chain;
#[allow(dead_code)]
#[path = "../../../../crates/rsf-game/src/lighting/hable.rs"]
mod hable;
mod inputs;
mod reference;
pub mod translated;

use crate::assets::{FullShader, Res};
use crate::scene::Target;
use chain::{Chain, PassRef, SharpenVignette, Step};
use half::f16;
use rsf_assets::Resolver;
use rsf_assets::shader::program::Blob;
use rsf_shader_xlate::gpu::Route;
use rsf_shader_xlate::{Pass, Translator, find};
use std::fmt::Write;
use std::path::Path;

/// A step's value for a constant-buffer field.
fn global(step: &Step, name: &str) -> Option<Vec<[f32; 4]>> {
    step.globals
        .iter()
        .chain([&chain::ROWS_TOP_DOWN])
        .find(|(n, _)| *n == name)
        .map(|(_, v)| vec![*v])
}

fn locate(sh: &FullShader<'_>, step: &Step) -> Res<(usize, usize)> {
    match step.pass {
        PassRef::Name(n) => find::find_pass(&sh.meta, n),
        PassRef::Index(i) => find::pass_index(&sh.meta, i),
    }
    .ok_or_else(|| format!("{}: no pass {:?}", sh.meta.name, step.pass).into())
}

#[derive(Default)]
struct Diff {
    values: usize,
    exact: usize,
    max_ulp: u32,
    max_abs: f32,
    nan_mismatch: usize,
}

/// Position of a half on the number line, in ulps.
fn ordered(v: f32) -> i32 {
    let bits = f16::from_f32(v).to_bits();
    let mag = i32::from(bits & 0x7fff);
    if bits & 0x8000 != 0 { -mag } else { mag }
}

fn diff(a: &Target, b: &Target) -> Diff {
    let mut d = Diff::default();
    for (x, y) in a.pixels.iter().flatten().zip(b.pixels.iter().flatten()) {
        d.values += 1;
        if x.is_nan() || y.is_nan() {
            d.nan_mismatch += usize::from(x.is_nan() != y.is_nan());
            d.exact += usize::from(x.is_nan() == y.is_nan());
            continue;
        }
        let ulp = ordered(*x).abs_diff(ordered(*y));
        d.exact += usize::from(ulp == 0);
        d.max_ulp = d.max_ulp.max(ulp);
        d.max_abs = d.max_abs.max((x - y).abs());
    }
    d
}

impl Diff {
    fn line(&self) -> String {
        let pct = 100.0 * self.exact as f64 / self.values.max(1) as f64;
        let nan = if self.nan_mismatch > 0 { format!(", {} NaN mismatches", self.nan_mismatch) } else { String::new() };
        format!("{pct:7.3}% bit-exact, max {} ulp (abs {:.3e}){nan}", self.max_ulp, self.max_abs)
    }
}

fn route(r: [Route; 2]) -> &'static str {
    match r {
        [Route::Wgsl, Route::Wgsl] => "wgsl",
        [Route::Spirv, Route::Spirv] => "spirv",
        _ => "mixed",
    }
}

/// A newer `dxcompiler.dll` than wgpu's minimum: `RSF_DXC`, else beside the executable.
fn dxc() -> Option<String> {
    let beside = std::env::current_exe().ok()?.with_file_name("dxcompiler.dll");
    std::env::var("RSF_DXC").ok().or_else(|| beside.exists().then(|| beside.display().to_string()))
}

/// Constant-buffer fields of `pass` the step gives no value (they read zero on both sides).
fn unset(pass: &Pass, step: &Step) -> Vec<String> {
    let mut out: Vec<String> = [&pass.vs_layout, &pass.ps_layout]
        .iter()
        .flat_map(|l| &l.cbuffers)
        .flat_map(|c| &c.fields)
        .filter(|f| global(step, &f.name).is_none())
        .map(|f| f.name.clone())
        .collect();
    out.sort();
    out.dedup();
    out
}

/// The vignette-only pass at intensity 0 must return its input texel for texel: proves
/// `chain::ROWS_TOP_DOWN` on the reference side (the translated side is diffed against it).
fn identity_step(screen: (u32, u32)) -> Vec<Step> {
    Chain {
        sharpen_vignette: Some(SharpenVignette {
            vignette: true,
            ..SharpenVignette::default()
        }),
        ..Chain::default()
    }
    .steps(screen)
}

pub fn cli(res: &Resolver<'_>, screen: (u32, u32), warp: bool, out: &Path) -> Res<bool> {
    let files = find::loose_files()?;
    let shaders = find::loose_named(res, &files, &chain::SHADERS)?;
    let blobs: Vec<Blob> = shaders.iter().map(|s| Blob::d3d11(&s.full)).collect::<Result<_, _>>()?;
    let mut steps = inputs::chain().steps(screen);
    let chain_len = steps.len();
    steps.extend(identity_step(screen));
    for other in inputs::other_variants() {
        steps.extend(other.steps(screen));
    }
    let images = inputs::images(screen);

    let dx = crate::d3d::device::create(warp)?;
    let reference = reference::run(&dx, &shaders, &steps, &images)?;
    let mut report = format!("xlate-post {}x{}, reference D3D11 on {}\n", screen.0, screen.1, dx.adapter);
    let same = diff(&reference[chain_len], &inputs_target(&images[&chain::Tex::Graded]));
    writeln!(report, "row order (vignette at 0 == input): {}", same.line())?;
    let mut ok = same.max_ulp <= 2;

    let translator = Translator::default();
    let mut passes = Vec::new();
    for (step, want) in steps.iter().zip(&reference) {
        let rgb = || want.pixels.iter().flat_map(|p| &p[..3]);
        let mean = rgb().map(|v| f64::from(*v)).sum::<f64>() / (want.pixels.len() * 3).max(1) as f64;
        let max = rgb().fold(0f32, |m, v| m.max(*v));
        let at = locate(&shaders[step.shader], step)?;
        let b = find::pass_blobs_from(&shaders[step.shader].full, &blobs[step.shader], at, &step.keywords)?;
        let pass = translator.pass(&b)?;
        let naga = |s: &rsf_shader_xlate::Stage| if s.wgsl.is_ok() { "wgsl ok" } else { "wgsl FAILED" };
        writeln!(
            report,
            "{:22} {}x{} reference rgb mean {mean:.4} max {max:.3}; vs {}, ps {}; unset: {}",
            step.label,
            step.size.0,
            step.size.1,
            naga(&pass.vs),
            naga(&pass.ps),
            unset(&pass, step).join(" ")
        )?;
        passes.push(pass);
    }

    let configs = [
        ("vulkan", wgpu::Backends::VULKAN, None, false),
        ("vulkan passthrough", wgpu::Backends::VULKAN, None, true),
        ("dx12 dxc", wgpu::Backends::DX12, dxc().map(|dxc_path| wgpu::Dx12Compiler::DynamicDxc { dxc_path }), false),
    ];
    for (name, backends, compiler, prefer_spirv) in configs {
        if backends == wgpu::Backends::DX12 && compiler.is_none() {
            writeln!(report, "\n[{name}] skipped: no dxcompiler.dll (set RSF_DXC)")?;
            continue;
        }
        let gpu = match translated::create(backends, compiler) {
            Ok(g) => g,
            Err(e) => {
                writeln!(report, "\n[{name}] no device: {e}")?;
                continue;
            }
        };
        writeln!(report, "\n[{name}] {} ({:?})", gpu.gpu.adapter, gpu.caps.backend)?;
        let alone = translated::run(&gpu, &passes, &steps, &images, &reference, prefer_spirv, false);
        for ((step, want), got) in steps.iter().zip(&reference).zip(&alone) {
            match got {
                Ok((r, t)) => writeln!(report, "  {:22} {:6} {}", step.label, route(*r), diff(want, t).line())?,
                Err(e) => {
                    ok = false;
                    writeln!(report, "  {:22} FAILED {e}", step.label)?;
                }
            }
        }
        let chained = translated::run(&gpu, &passes[..chain_len], &steps[..chain_len], &images, &reference, prefer_spirv, true);
        if let Some(Ok((_, t))) = chained.last() {
            writeln!(report, "  {:22} {:6} {}", "whole chain, own inputs", "", diff(&reference[chain_len - 1], t).line())?;
        }
    }
    print!("{report}");
    std::fs::create_dir_all(out)?;
    std::fs::write(out.join("xlate-post.txt"), &report)?;
    Ok(ok)
}

fn inputs_target(img: &crate::scene::Image) -> Target {
    Target {
        width: img.width,
        height: img.height,
        pixels: img
            .data
            .as_chunks::<8>()
            .0
            .iter()
            .map(|p| [0, 2, 4, 6].map(|i| f16::from_le_bytes([p[i], p[i + 1]]).to_f32()))
            .collect(),
    }
}

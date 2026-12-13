//! `selftest`: one HLSL program compiled by d3dcompiler_47 (fxc's compiler) and its hand-written
//! WGSL twin run through the full oracle path (scene quad, column-major constant buffer,
//! texture + point sampler, two MRTs, readback, diff). They must agree to `TOLERANCE`.

use crate::assets::Res;
use crate::d3d::{self, fxc};
use crate::diff;
use crate::ours;
use crate::scene::{self, Image};
use std::collections::BTreeMap;
use std::path::Path;

pub const TOLERANCE: f32 = 2e-6;

const HLSL: &str = r"
cbuffer Params : register(b0) { float4 k; float4x4 m; };
Texture2D tex : register(t0);
SamplerState smp : register(s0);
struct VI { float3 pos : POSITION; float4 uv : TEXCOORD0; float4 col : COLOR; };
struct VO { float4 pos : SV_Position; float2 uv : TEXCOORD0; float4 col : COLOR; };
VO vs(VI i) {
    VO o;
    o.pos = mul(m, float4(i.pos, 1.0));
    o.uv = i.uv.xy;
    o.col = i.col;
    return o;
}
struct PO { float4 a : SV_Target0; float4 b : SV_Target1; };
PO ps(VO i) {
    PO o;
    float4 t = tex.Sample(smp, i.uv * k.z);
    float3 n = normalize(float3(i.uv * 2.0 - 1.0, 0.5));
    o.a = float4(i.uv, i.col.z * k.x + k.y, saturate(dot(n, float3(0.3, 0.5, 0.8))));
    o.b = float4(t.rgb * i.col.rgb, lerp(t.a, i.col.a, 0.25));
    return o;
}
";

const WGSL: &str = r"
struct Params { k: vec4<f32>, m: mat4x4<f32> }
@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var tex: texture_2d<f32>;
@group(0) @binding(2) var smp: sampler;
struct VI { @location(0) pos: vec3<f32>, @location(3) uv: vec4<f32>, @location(7) col: vec4<f32> }
struct VO { @builtin(position) pos: vec4<f32>, @location(0) uv: vec2<f32>, @location(1) col: vec4<f32> }
@vertex fn vs_main(i: VI) -> VO {
    // HLSL mul(m, v) on column-major registers = WGSL column-major m * v.
    return VO(p.m * vec4(i.pos, 1.0), i.uv.xy, i.col);
}
struct PO { @location(0) a: vec4<f32>, @location(1) b: vec4<f32> }
@fragment fn fs_main(i: VO) -> PO {
    let t = textureSample(tex, smp, i.uv * p.k.z);
    let n = normalize(vec3(i.uv * 2.0 - 1.0, 0.5));
    let a = vec4(i.uv, i.col.z * p.k.x + p.k.y, saturate(dot(n, vec3(0.3, 0.5, 0.8))));
    let b = vec4(t.rgb * i.col.rgb, mix(t.a, i.col.a, 0.25));
    return PO(a, b);
}
";

/// A 64 x 64 sRGB test pattern.
fn pattern() -> Image {
    let mut img = Image::solid("pattern", [0; 4], true);
    img.width = 64;
    img.height = 64;
    img.data = (0..64 * 64)
        .flat_map(|i| {
            let (x, y) = ((i % 64) as u8, (i / 64) as u8);
            [x * 4, y * 4, (x ^ y) * 4, 255 - x * 2]
        })
        .collect();
    img
}

/// Column-major bytes of a row-major matrix (HLSL default packing).
pub fn matrix_bytes(m: &[[f32; 4]; 4]) -> Vec<u8> {
    (0..4)
        .flat_map(|c| (0..4).map(move |r| m[r][c]))
        .flat_map(f32::to_le_bytes)
        .collect()
}

fn cb_bytes() -> Vec<u8> {
    let mut cb: Vec<u8> = [0.75f32, 0.125, 3.0, 0.0]
        .iter()
        .flat_map(|f| f.to_le_bytes())
        .collect();
    cb.extend(matrix_bytes(&scene::view_proj()));
    cb
}

pub fn run(warp: bool, out: &Path) -> Res<bool> {
    let vs = fxc::compile(HLSL, "vs", "vs_5_0")?;
    let ps = fxc::compile(HLSL, "ps", "ps_5_0")?;
    let cb = cb_bytes();
    let (verts, idx) = scene::quad();
    let img = pattern();
    let (w, h) = (256, 256);
    let dx = d3d::device::create(warp)?;
    let reference = d3d::draw::run(
        &dx,
        &d3d::draw::Job {
            vs: &vs,
            ps: &ps,
            vs_cbuffers: vec![(0, cb.clone())],
            ps_cbuffers: vec![(0, cb.clone())],
            vs_textures: Vec::new(),
            ps_textures: vec![(0, &img)],
            samplers: vec![0],
            vertices: &verts,
            indices: &idx,
            targets: vec![true, true],
            width: w,
            height: h,
            mesh: None,
        },
    )?
    .into_iter()
    .flatten()
    .collect::<Vec<_>>();
    let gpu = ours::gpu::create(warp)?;
    let ours_out = ours::draw::run(
        &gpu,
        &ours::draw::Job {
            wgsl: WGSL,
            uniforms: BTreeMap::from([((0, 0), cb)]),
            textures: BTreeMap::from([((0, 1), &img)]),
            vertices: &verts,
            indices: &idx,
            targets: 2,
            width: w,
            height: h,
        },
    )?;
    println!(
        "selftest: D3D11 on {:?}, wgpu on {:?}",
        dx.adapter, gpu.adapter
    );
    println!("{}", diff::HEADER);
    let mut ok = true;
    for (i, (a, b)) in reference.iter().zip(&ours_out).enumerate() {
        let d = diff::compare(a, b);
        println!("{}", diff::row(&format!("SV_Target{i}"), &d));
        diff::write_images(out, &format!("selftest-rt{i}"), a, b)?;
        ok &= d.max_abs() <= TOLERANCE && d.channels.iter().all(|c| c.non_finite == 0);
    }
    // Negative control: a 1e-4 change in the WGSL maths must show.
    let perturbed = WGSL.replace("i.col.a, 0.25", "i.col.a, 0.2501");
    let bad = ours::draw::run(
        &gpu,
        &ours::draw::Job {
            wgsl: &perturbed,
            uniforms: BTreeMap::from([((0, 0), cb_bytes())]),
            textures: BTreeMap::from([((0, 1), &img)]),
            vertices: &verts,
            indices: &idx,
            targets: 2,
            width: w,
            height: h,
        },
    )?;
    let caught = diff::compare(&reference[1], &bad[1]).max_abs();
    println!("negative control (0.25 -> 0.2501): max abs {caught:.3e}");
    ok &= caught > TOLERANCE;
    println!(
        "selftest {} (tolerance {TOLERANCE:e})",
        if ok { "PASS" } else { "FAIL" }
    );
    Ok(ok)
}

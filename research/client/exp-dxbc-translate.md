# Experiment: vanilla DXBC → SPIR-V → WGSL for rsf-game

One-day feasibility run, 2026-12-12, the installed client, RTX 4070 Ti SUPER. Question: can rsf-game
run vanilla's compiled D3D11 shaders through automatic translation instead of hand-written WGSL?
Background: `external-tools.md` § 3. Code, tools and outputs: `out/exp/dxbc-translate/` (untracked).

## Verdict

**Go, as a second shader path, not as a drop-in for the Bevy material path.** The translated
`Rust/Standard` DEFERRED vertex + pixel shaders reproduce shader-oracle's D3D11 output **bit for
bit** (0 ulp on all 4 × 65,536 px × 4 channels) through wgpu 30.0.1 on Vulkan (WGSL and raw SPIR-V)
and on DX12 with DXC. The shader maths is free; the cost moves to a loader that feeds vanilla's
interface (Unity cbuffers, Unity-space vertices, vanilla MRTs) and to SPIR-V fix-ups for naga (§ naga).

- vkd3d-shader 1.19 translated **835 of 835** blobs (vs/ps/hs/ds/gs); all pass `spirv-val`.
- naga 30 accepts **80 %** of a 300-blob random sample of material-selected variants with the
  fix-ups written today (1–3, half of 4); DEFERRED pixel shaders 61/61, FORWARD pixel shaders 4/39.
- DX12 with FXC (bare wgpu's default) is **wrong**: RT2 and RT3.a come out 0. Needs DXC or Vulkan.
- Not solved by translation: skinning, instancing, tessellation (ocean), our packed G-buffer.

## What ran

| Step | Tool | Result |
|---|---|---|
| DXBC → SPIR-V | `vkd3d-compiler.exe` 1.19, Fedora rawhide `mingw64-vkd3d` RPM unpacked with bsdtar (MSYS2 has no vkd3d package) | 835/835 ok, 0 warnings; ~2 ms per large PS in-process (CLI spawn dominates: ~100 ms) |
| Validate | `spirv-val --target-env vulkan1.1` (Fedora `mingw64-spirv-tools` 2026.4) | 835/835 |
| SPIR-V → WGSL | naga 30.0.1 `spv-in` → validate → `wgsl-out` → `wgsl-in` → validate (harness `dxt batch`) | see § naga |
| Execute | harness `dxt draw` (one captured draw) and `dxt pipe` (pipeline creation per vs+ps pair), wgpu 30.0.1 as in `Cargo.lock` | bit-exact, § Execution |

Not obtained: tint, naga-cli (naga used as a library). spirv-cross (MSYS2) is unpacked, unused. No Vulkan SDK here.
Blob sets: 327 from earlier `rsf-shader-dump` runs (`out/oracle/dxbc`: Terrain 224, built-in
DeferredShading 103) and 508 extracted today (`work/blobs/*/index.tsv`): Post FX Stack all 111,
SharpenAndVignette 6, RRP DeferredLighting 51, DeferredIndirectLighting 4, Standard DEFERRED top 20
material combos, Terrain and Core/Foliage DEFERRED pairs, hull/domain/geometry 10, random sample 300.

**Install note:** today's extractor found `Hidden/RustRenderPipeline/*` in `globalgamemanagers.assets`, not
`resources.assets` (91 shaders, none RRP). Not cross-checked against shader-oracle's `loose_shaders`, which reads the latter.

## Execution proof

Test vector: `out/oracle/rdc/export/draws/2`, a RenderDoc capture of `shader-oracle run` on a
`Rust/Standard` sub 0 pass 2 (DEFERRED) material: VS/PS DXBC, 5 + 4 constant buffers, 14 textures
(BC1/BC7/RGBA8, one cube), 10 samplers, one 120-byte-stride vertex buffer, four RGBA32F targets
before/after. Its own `replay` floor against the capture is 0. The harness re-issues the draw from
`draw.json` with the translated modules and compares each target with `rt<i>-after.bin`.

| Path | rt0 | rt1 | rt2 | rt3 |
|---|---|---|---|---|
| Vulkan, WGSL text via naga | 0 ulp | 0 ulp | 0 ulp | 0 ulp |
| Vulkan, vkd3d SPIR-V passthrough (`PASSTHROUGH_SHADERS`, no naga) | 0 ulp | 0 ulp | 0 ulp | 0 ulp |
| DX12, WGSL, `WGPU_DX12_COMPILER=dxc` (Windows SDK `dxcompiler.dll`) | 0 ulp | 0 ulp | 0 ulp | 0 ulp |
| DX12, WGSL, FXC | 0 ulp | 0 ulp | **all 0** (max abs 1.0) | **.a = 0** (ref 1/255) |

All 262,144 channel values per target are bit-identical in the first three rows. No Y flip, no row
flip: vkd3d emits D3D clip space, naga `adjust_coordinate_space: false` (wgpu's own SPIR-V front
end uses the same setting), front face from the capture (`front_ccw` false → `Cw`).

**FXC failure:** vkd3d (like DXBC) keeps integers in float registers through `bitcast`. Small
integers are denormal bit patterns; the HLSL that naga emits, compiled by FXC, loses them (the 12-bit
packed normal and the rendering-layer byte). Bevy 0.20's default has both a dynamic-DXC and an FXC
branch (`bevy_render/src/settings.rs:114-124`), so a translated path must check for and refuse FXC. Vulkan has no guarantee either (no `DenormPreserve` requested),
it just held on this NVIDIA driver; Wine relies on the same behaviour.

Cost on this machine, Standard pair: vkd3d ~2 + 2 ms; naga spv-in 0.3 + 0.6 ms, validate 0.2 + 0.4 ms,
wgsl-out + reparse 2.3 + 11.5 ms; pipeline creation (driver compile) 60 ms Vulkan / 90 ms DX12-DXC per
pair in the census, terrain 157 / 266 ms. PS: 16.5 KB DXBC → 95 KB SPIR-V → 1,918 lines of WGSL.

## How the interface comes out

- **cbuffers:** one uniform block per `cbN`, typed as a vec4 array of the declared size, nothing
  else (Unity strips RDEF). Names come only from rsf-assets' per-variant layouts
  (`shader-oracle layouts`). In WGSL:
  `struct cb246_struct { member: array<vec4<f32>, 246> }` / `var<uniform> cb0_0_: cb246_struct;`
  and reads such as `cb3_3_.member[62u][2u]`.
- **Textures and samplers:** separate (`t5`, `s3`), not combined; image types follow the DXBC
  declaration (2D, cube, array; `Buffer<>`/`StructuredBuffer<>` SRVs become texel buffers).
- **Bindings:** the CLI has no binding flags. It numbers every resource sequentially in set 0 per
  shader (cb, then s, then t), so VS and PS collide. The C API (`vkd3d_shader_interface_info`:
  `vkd3d_shader_resource_binding { type, register_space, register_index, shader_visibility, flags,
  binding{set, binding} }`, plus combined-sampler and push-constant tables; read in the 1.19 header)
  sets them at compile time. The harness instead keeps vkd3d's `OpName`s (`cb0_0`, `t5`, `s3`) and
  rewrites bindings from the register: group = stage, cb → `reg`, t → `100 + reg`, s → `300 + reg`,
  either in naga IR or, for passthrough, by patching `OpDecorate` (binding = rank in the layout,
  because wgpu-hal Vulkan numbers bindings with a running counter).
- **Vertex inputs / varyings / targets:** location = ISGN/OSGN register. `SV_Target4` (uint) is an
  output with no target bound; wgpu accepts that.
- **Always emitted:** `gl_PointSize` in every VS (naga's WGSL and HLSL writers reject it).

## naga: what fails

With the fixes marked *done*, per set (naga ok / blobs): Standard DEFERRED 22/22, Terrain
pair 2/2, Foliage pair 2/2, Post FX Stack 105/111, SharpenAndVignette 6/6, RRP DeferredLighting 27/51,
DeferredIndirectLighting 3/4, hull/domain/geometry 0/10, random sample 240/300 (DEFERRED ps 61/61,
DEFERRED vs 17/21, FORWARD ps 4/39, FORWARD vs 9/25, FORWARD_DELTA 39/39, ShadowCaster 39/40).
Pipelines created (`dxt pipe`, same on Vulkan and DX12-DXC): Standard 14/20, Terrain 1/1, Foliage
1/1, Post FX 81/87, SharpenAndVignette 3/3, DeferredLighting 1/25, DeferredIndirect 1/2.

| # | Failure | Cause | Where it bites | Fix |
|---|---|---|---|---|
| 1 | `wgsl-out: Unsupported builtin PointSize` | vkd3d always writes it | every VS | *done:* decoration rewritten to a free location |
| 2 | `UnsupportedRelationalFunction(IsNan)` | D3D `ftoi` (NaN → 0); WGSL has no isNan | most PS | *done:* IR rewrite to `x != x` (bit-exact above); not needed if modules go to wgpu as naga IR / SPIR-V source |
| 3 | `SPV_KHR_shader_draw_parameters` | `SV_VertexID`/`SV_InstanceID` = index − base | fullscreen-triangle VS, `INSTANCING_ON` VS (106 blobs) | *done:* base becomes a zero private; loader must draw with base 0 |
| 4 | `UnsupportedImageDim` | texel buffers; WebGPU has none | light lists, shadow cascades, instancing (91 blobs) | *half done:* retyped as 1D textures; fetches still need an explicit LOD operand, then 1 blob class shows a uint + sint add |
| 5 | `Float literal is NaN` | integer immediates stored as float constants | 106 blobs: FXAA, lighting passes, most FORWARD PS | SPIR-V pass: load the bits from a private `u32` and bitcast at function entry (WGSL forbids NaN constants) |
| 6 | `InconsistentComparisonSampling` | one shadow map sampled with and without compare | 39 blobs: RRP lighting, FORWARD PS | SPIR-V pass: split into a depth and a float binding of the same view |
| 7 | `@interpolate(flat)` missing on integer I/O | vkd3d decorates only the PS side | 32 VS (instancing id) | add `Flat` to integer outputs |
| 8 | `primitive_index` extension | `SV_PrimitiveID` | 6 of 20 Standard pairs | request the wgpu feature |
| 9 | `UnsupportedExecutionModel` | hull, domain, geometry | Ocean, CarvablePumpkin, DebugLine | none in WebGPU; hand port or CPU tessellation |
| 10 | `ImageQueryLod` | `CalculateLevelOfDetail` | 1 blob (Livestock FORWARD) | none in WGSL; rewrite with derivatives |

None of 1–8 or 10 exist on the Vulkan passthrough path: the SPIR-V is used as vkd3d wrote it.
tint was not tried; 5, 6 and 9 are WGSL language limits, so it would not help there.

## Variants (census over the install, `variants/census.md`)

- 550 Shader objects, 218 used by materials; 9,336 materials collapse to 707 (shader, keyword set) groups.
- 70,825 compiled blobs in the install (58,047 ps); material keywords alone select **1,587** (2.2 %);
  DEFERRED pass: 23,606 compiled, **498** selected (126 vs, 368 ps).
- Each keyword combination is a separate blob; there is no runtime branching to exploit.
  `Rust/Standard`: 3,972 materials, 114 keyword sets, 4,140 blobs, 178 selected, DEFERRED 79 (5 vs + 74 ps).
- Renderer-set keywords multiply the selected count: `LIGHTPROBE_SH` (75 shaders), `INSTANCING_ON`
  (72), `DIRECTIONAL`, `SHADOWS_*`, `POINT`/`SPOT`, `PROCEDURAL_INSTANCING_ON`. Upper bound with
  those free: 40,428 overall, 17,446 DEFERRED. A realistic session sits near the low end.
- 54 of the 218 used shaders have a DEFERRED pass; they hold 7,529 of 9,303 materials (81 %).

## Integration into rsf-game

What exists (recon of `crates/rsf-game`): `RustMaterial = ExtendedMaterial<StandardMaterial,
RustSurface>` (`src/material/gpu.rs`), 33 hand-written WESL/WGSL files (3,601 lines), Bevy's mesh
VS, and vanilla's RT0–RT3 **bit-packed into Bevy's one `Rgba32Uint` deferred target**
(`rrp_gbuffer.wesl`; RT3 as RGB9E5, no RT4). RRP lighting is one fullscreen pipeline with our own
`RrpParams`. `shader::{program, variant, params, blob_params}` is used only by shader-oracle.

A translated module cannot be a Bevy `Material` shader: it has no mesh/view bind groups, its own
vertex layout and five MRT outputs. It plugs in as **our own render pass** next to the RRP lighting
pass (`src/rrp/`), with pipelines from `RenderDevice` (passthrough) or `PipelineCache` (naga route).

| Need | State |
|---|---|
| Variant selection, cbuffer layout by name | in rsf-assets, verified by `shader-oracle layouts`; move the fill (`tools/shader-oracle/src/refscene/material.rs`, `values.rs`, `globals.rs`) into a crate rsf-game can use |
| Unity globals per frame / per draw | new: `unity_MatrixVP`, `unity_ObjectToWorld`/`WorldToObject`, `_ZBufferParams`, `_Time`, SH, wind, wetness, terrain. Today they exist by name only in the fidelity dump (`fidelity_mode/passdump/inputs.rs`) |
| Unity-space geometry | `convert.rs` mirrors Z and reverses winding at load. Feed the VS mirror·M·mirror matrices and un-mirrored vertex streams, or keep a second vertex buffer |
| G-buffer | either a real 4-MRT pass in vanilla formats plus a pack step into the `Rgba32Uint` target, or switch RRP lighting to read MRTs |
| Skinning | vanilla VS has none (Unity skins before the VS); Bevy skins in the VS. Needs a skinning pre-pass (compute or CPU) for every skinned mesh on this path |
| Instancing / batching | `INSTANCING_ON` variants read a per-instance array cbuffer by `SV_InstanceID`; without them, one draw and one per-draw cbuffer per object (no Bevy batching) |
| Shadows, motion vectors | ShadowCaster blobs translate (39/40 in the sample); pass state and bias from ShaderLab, not from Bevy's prepass |
| Pass state | rsf-game reads blend/zwrite/cull/queue (`material/state.rs`); stencil and LightMode tags still to read |
| Backend | Vulkan, or DX12 with DXC enforced; passthrough is Vulkan only (DX12 DXBC passthrough is ruled out in `external-tools.md`) |

**Startup:** translating all 1,587 material-selected blobs costs ~3 s of vkd3d + 5–15 s of naga
single-threaded, 90 % of it the WGSL text round trip (skip it: hand wgpu the naga module), and
60–270 ms of driver compile per pipeline. So: translate lazily on first use, key a cache in the
user's cache dir by DXBC hash + translator version (rsf-game has no cache dir yet; shader-oracle's
`gputap/cache.rs` is the only precedent), and rely on wgpu's pipeline cache for the driver part.
The cache is derived from Facepunch's bytecode: it stays on the player's machine, like the install.

**Licence:** vkd3d is LGPL 2.1+. `libvkd3d-shader-1.dll` is 1.5 MB and imports only
`libgcc_s_seh-1.dll` and msvcrt, so shipping the DLL (dynamic link, replaceable) or the CLI is fine;
do not link it statically into rsf-game. No Rust binding exists in tree: ~150 lines of FFI over
`vkd3d_shader_compile`. Fedora's build is 1.19; `external-tools.md` cites 2.x releases, not checked here.

## Coverage estimate for the 207 unported shaders

- **Shader code:** all but the 3 tessellation/geometry shaders used by materials (Ocean,
  CarvablePumpkin, DebugLine) translate. On Vulkan passthrough that is everything else today; via
  naga it is the DEFERRED pixel shaders today and the FORWARD ones after fixes 5 and 6.
- **~43 unported shaders with a DEFERRED pass** (54 minus the 11 mapped families) are covered by
  one generic G-buffer loader: Standard variants (Cloth, Wind, Decal …), Blend 4-Way, Packed Mask
  Blend, Skin, Autodesk Interactive, LocalCoord/WorldCoord. This is where the path pays off most:
  exact maths for ~10 % of materials that now go through a lossy mapping, and it also replaces
  hand-port maintenance for the 11 mapped families when a game build changes a shader.
- **~164 forward-only shaders** (54 particle, 47 UI, deferred decals, water, sky, FX): the blobs
  translate, but each needs forward-pass globals (lights, fog, probes), sorting and blending in our
  renderer first. Translation removes the per-shader port, not the pass infrastructure.
- **Post and lighting:** SharpenAndVignette, bloom, grading, OverlayUber translate and create
  pipelines now (81/87); FXAA and RRP lighting need fixes 5 and 6 or passthrough.

## Work estimate

| Piece | Estimate |
|---|---|
| vkd3d FFI + fixes 1–8 as a tested crate, cache | 1–1.5 weeks |
| Cbuffer fill + globals in rsf-game (lift from shader-oracle), Unity-space transforms | 1–1.5 weeks |
| G-buffer pass for static opaque meshes, pack into the existing target, DXC/Vulkan gate | 1 week |
| Shadow caster, instancing, skinning pre-pass | 2–3 weeks |
| Forward/transparent pass infrastructure (particles, UI, decals) | separate project; needed by hand ports too |

First slice: the post stack (fullscreen, one cbuffer) and one unported DEFERRED family behind a flag, checked as `dxt draw` does.

## Open points

- Only one draw was executed. Post, terrain and foliage got pipeline creation only (no captured vector on disk).
- Denormal preservation is driver behaviour on both backends; test AMD and Intel before relying on it.
- Fix 4's 1D retype caps a buffer at the 1D texture size limit; large instance buffers need a 2D rewrite.
- vkd3d's C API bindings were read in the header, not exercised (the harness rebinds after the fact).

Reproduce, under `out/exp/dxbc-translate/`: `scripts/vkd3d-batch.sh <dxbc dir> work/spv/<set>`,
`scripts/naga-batch.sh` (builds `harness/`), `scripts/run-std.sh` (the draw; `WGPU_DX12_COMPILER=dxc`
with `dxcompiler.dll` on PATH, `DXT_PASSTHROUGH=1`), `dxt.exe pipe ...`, `variants/` (census, extraction).

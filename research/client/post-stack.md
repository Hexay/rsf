# Post stack port scope — vanilla RRP post → rsf-game

Scope 2026-11-21, client 26140533 (= staging 26139947 managed `Rust.RenderPipeline.dll`). Sources:
RRP decompile `out/decomp/renderpipeline/` (re-created this session with ilspycmd 9.0.0.7889 from
`C:/rust-builds/staging-26139947/RustDedicated_Data/Managed/Rust.RenderPipeline.dll`; `out/decomp`
was gone), client metadata (`out/il2cpp/meta-strings.txt`, `out/il2cpp/26140533/inspector/*.tsv`,
`ghidra-in/cpp/appdata/il2cpp-types.h`), bundle dumps (`rsf-assets-scan --behaviour`, `--sky`),
`rsf-shader-dump --list`. Facepunch code paraphrased only; citations are Type.Method.

## 1. Vanilla frame: where post runs

Not PPv2 and not OnRenderImage. RRP is a RenderGraph SRP; post = `PostFXPass.Record`, called from
`CameraRenderer.DeferredRenderPath` after refraction, when `IsPostProcessingEnabledForCamera`
(camera type <= SceneView, pipeline + camera `postProcessingEnabled`); else `FinalPass` (copy).
Effects outside RRP's own code are `RustRendererFeature`s (Assembly-CSharp, IL2CPP) enqueued at
`RenderPassEvent`s (`RenderPassEvent.cs`) through `RustRenderer.RecordCustomRenderGraphPasses`.
Parameters come from SRP `Volume`s (`VolumeManager.instance.stack.GetComponent<T>()`); the PPv2
classes (`PostProcessLayer`, `UnityStandardAssets.ImageEffects.*`) are the built-in-pipeline path
and unused with `-rrp.enabled 1`.

Deferred path order (`CameraRenderer.DeferredRenderPath`), post-relevant hooks marked:

| # | Step | Notes |
|---|---|---|
| 1 | shadows, Setup, **GBuffer** | features at BeforeRenderingGBuffer / AfterRenderingGBuffer(_BeforeCopy) |
| 2 | CopyAttachments (depth) | `_CameraDepthTexture` |
| 3 | DeferredIndirectLighting draw + combine, Deferred(+)Lighting | ported (`crate::rrp`) |
| 4 | Skybox, Opaque forward, **MotionVectorPass** | `_CameraMotionVectorsTexture` (needed by TAA/SMAA-temporal/motion blur) |
| 5 | CopyAttachments (opaque colour), RefractionFilter, Transparent, RefractionCopy, Refractive | |
| 6 | BeforeRenderingPostProcessing features | SSAO / DoF / lens dirt likely here or earlier: **untraced** (§5 D3) |
| 7 | `PostFXPass.Record` (below) | |
| 8 | AfterRenderingPostProcessing features, `PostFXBackBufferBlitPass` | bicubic/upscale blit to back buffer |

`PostFXPass.Record` order (`PostFXPass.cs:104-140`):

| # | Pass (class.Record) | Shader / passes | Inputs | Volume / settings |
|---|---|---|---|---|
| a | `DLSSPass` | native | colour, depth, MV | `graphics.dlss`; tier 1-2 off |
| b | `TemporalAntiAliasingPass` | pipeline `temporalAntiAliasingShader` (bundle has `Hidden/PostProcessing/RustTemporalAntialiasing`) | colour, `_CameraDepthTexture`, MV, `TemporalHistory`, `Jitter` | `CameraBufferSettings.temporalAntiAliasingSettings` |
| c | `SubpixelMorphologicalAntiAliasingPass` | smaaShader, `_AreaTex`/`_SearchTex`/`_BlendTex`, temporal history | colour, MV | smaa settings |
| d | `MotionBlurPass` | motionBlurShader; tile-max/neighbour-max (`_VelocityTex`, `_TileMaxLoop`) | MV + MV depth | `motionBlurSettings` |
| e | `LogHistogramPass` + `AutoExposurePass` | compute; `_HistogramBuffer` → 1x1 `_AutoExposureTex`, `AutoExposureHistory` | colour | AutoExposure |
| f | `ColorLutPass` | `Post FX Stack` p7+mode (p11 "Color Grading Custom") → 32x32² strip, LDR format, LogC in when HDR | — | ColorAdjustments, WhiteBalance, SplitToning, ChannelMixer, ShadowsMidtonesHighlights, LiftGammaGain, ToneMapping, HSVRemap |
| g | `BRP_BloomPass` | `brpBloomShader` passes Prefilter13/4, Downsample13/4, UpsampleTent/Box (fastMode = the 4-tap/box set) | colour (after a-d), `_AutoExposureTex` | BRP_Bloom (+ dirt texture, `_Bloom_DirtTileOffset`) |
| h | `UberPostPass` "Overlay Uber Pass" | `Post FX Stack` p17 OverlayUber (+p18/19 grain bake) | colour, LUT, bloom, auto exposure, grain | ChromaticAberration, Grain, GreyScale, ScreenOverlay, Frost; keywords `_BLOOM_ON`, `_BLOOM_LOW`, `_CHROMATIC_ABERRATION`, `_SCREEN_OVERLAY_ON` |
| i | `BlurOptimizedPass` | blurShader (`_BlurDepth`, radial) | colour, depth | BlurOptimized (gameplay: menus/hurt) |
| j | "Final Post FX" | `Post FX Stack` p14/15 FXAA(+luma) | colour | `fxaaSettings` (off when SMAA/DLSS) |
| k | `SharpenAndVignettePass` | sharpenAndVignetteShader p0 sharpen / p1 vignette / p2 both | colour (display-referred, after LUT) | SharpenAndVignette (`_px,_py,_strength,_clamp`, `_Vignette_Settings/Center/Color`) |

Points that matter for a port:
- Bloom is computed from the **pre-exposure HDR** colour, exposure applied inside its prefilter
  (`_AutoExposureTex` bound in `BRP_BloomPass.Render`); threshold/clamp are GammaToLinear'd and
  knee-packed in `BRP_BloomPass.Record` (`_Threshold` = t, t-k, 2k, 0.25/k). Iterations =
  floor(log2(max(w',h')) + min(diffusion,10) - 10) clamped 1..16, first level at half res with
  anamorphic squash; `_Bloom_Settings.y` = 2^(intensity/10) - 1. Bloom is added in OverlayUber
  before the LUT, with the dirt texture.
- Vanilla grades through a baked LUT; rsf-game grades per pixel (`rust_post.wgsl`). The oracle
  already shows the maths agree (FIDELITY.md § Terrain and post in the reference: SSIM 0.999).
- Sharpen and vignette run **after** tonemap/LUT and after FXAA, on the 0..1 image.
- Intermediate formats: `DefaultFormat.HDR` when `allowHDR` (captures show R16G16B16A16; the LUT is
  `DefaultFormat.LDR`).

### RustRendererFeatures (client-only, IL2CPP; settings from `content.bundle` CAB-e2446…)

| Feature (class) | Bundle settings (`rsf-assets-scan --behaviour <class>`) | Shaders | Inputs |
|---|---|---|---|
| `SSAORendererFeature` = Amplify Occlusion (`AmplifyOcclusion+SSAOParams` in metadata) | ApplyMethod 0 (PostEffect), SampleCount 1 (Medium), PerPixelNormals 3 (G-buffer octa), Intensity 0.6, Radius 0.3, PowerExponent 1.25, Bias 0.75, Thickness 0.25, Downsample 1, Fade 1.75+3.25 → intensity 0.6 / radius 7.5 / power 2 / thickness 0.4, Tint (0.031,0.035,0.051), FadeToTint (0.243,0.243,0.255), Blur 2 px x2 sharpness 10, Filter (temporal) on blend 0.75 response 0.5 | `Hidden/Amplify Occlusion/Occlusion` (17 p), `/Blur` (8), `/Apply` (20) | depth, RT2 normals, history + MV (temporal filter) |
| `ContactShadowsRendererFeature` (SEScreenSpaceShadows) | 16 samples, range 0.5, zThickness 0.3, stochastic, bilateral blur 1 | path id -5551651189569904803 | depth; `graphics.contactshadows` |
| `DepthOfFieldRendererFeature` (+ `DepthOfFieldVolumeComponent`) | main_base_RRP: aperture 13.16, focalLength 4.4, focalSize 0.05, maxBlurSize 2, highRes 1, samples 2 | path id -5697934604301833790 | depth; `graphics.dof` |
| `LensDirtinessRendererFeature` (+ `LensDirtinessVolumeComponent`) | volume only in `explosion_RRP` | `Hidden/PostProcessing/LensDirtiness` (6 p)? | colour |
| Atmosphere / VolumetricFog / VolumetricClouds / PostSubsurface | not post-stack; separate ports | | |

`RustCamera<T>` (IL2CPP; fields `ssao: AmplifyOcclusionEffect`, `contactShadows`,
`post: PostProcessLayer`, `baseEffectVolume`, `baseEffectVolumeRRP: Volume`,
`il2cpp-types.h` struct `RustCamera_1_ScreenshotCamera___Fields`) is the per-frame applier of the
`effects.*`/`graphics.*` toggles. Its methods are obfuscated (`%sha`); the mapping convar → feature
`SetActive` / volume override is **not traced** (§5 D3).

**Sun shafts:** no RRP pass or renderer feature exists. Only BRP-path classes:
`UnityStandardAssets.ImageEffects.SunShafts` (`Hidden/SunShaftsComposite`, `PrepareSunShaftsBlur`)
and PPv2 custom `GodRays` (`Hidden/PostProcessing/GodRays`). Under RRP `effects.shafts` is probably
inert (or drives Atmosphere/VolumetricFog). Verify with a tier-2 capture before porting anything.

**Lens dirt:** two candidates — BRP_Bloom's dirt (main_base_RRP `dirtIntensity` 5 with a dirt
texture, so it is on whenever bloom is) and `LensDirtinessRendererFeature`. Which one
`effects.lensdirt` gates is untraced.

### Convars (client.cfg names; tier presets `data/fidelity/presets.toml`)

| Convar | Vanilla target (RRP) | Confidence |
|---|---|---|
| `effects.bloom` | BRP_Bloom active/intensity | med (name only) |
| `effects.ao` | SSAORendererFeature | med |
| `effects.sharpen`, `effects.vignet` | SharpenAndVignette `applySharpen`/`applyVignette` (profile `sharpen_vignette_RRP`: vignette 0.08, roundness 1, smoothness 1, black — research/13 values, build 25903346; not among the scene's global volumes, so client code adds it) | med |
| `effects.lensdirt` | bloom dirt or LensDirtiness feature | low |
| `effects.shafts` | none under RRP? | low |
| `effects.motionblur` | `CameraBufferSettings.motionBlurSettings` | med |
| `effects.antialiasing` (0 none, FXAA/SMAA/TAA = `AntiAliasingType` None/FXAA/SMAA/TSSAA) | `CameraBufferSettings` fxaa/smaa/taa | med |
| `graphics.dof`, `graphics.contactshadows`, `graphics.dlss/dlaa`, `graphics.renderscale` | features / `CameraBufferSettings` | med |

## 2. Shader bytecode / metadata

- RRP's own post shaders (`Hidden/RustRenderPipeline/Post FX Stack` 20 passes, BRP bloom,
  SharpenAndVignette, MotionBlur, TAA, SMAA, Blur) live in `RustClient_Data/resources.assets`
  (no type trees). `shader-oracle` reads them (`tools/shader-oracle/src/refscene/post.rs` already
  runs "Color Grading Custom" + "OverlayUber"; README § runtime). `rsf-shader-dump` does **not**:
  `--list "post fx"` finds nothing; it reads bundles only. Extending it (or adding an oracle
  `extract` for resources.assets) is a prerequisite for reading bloom/sharpen DXBC offline.
- Feature shaders are in bundles: `rsf-shader-dump --extract "Hidden/Amplify Occlusion/Occlusion"`
  etc. (`docs/client/FIDELITY.md` § Offline shader bytecode; `-params.txt` gives cb names).
  Feature shader path ids above resolve via the CAB's PPtrs.
- Volume profiles: `rsf_assets::sky::post` (`crates/rsf-assets/src/sky/post.rs`) already reads every
  component's overridden scalar/vector params generically (BRP_Bloom, DoF, LensDirtiness appear
  in `rsf-assets-scan --sky`). Texture params (bloom `dirtTexture`) are dropped by `param()`
  (`post.rs:31`): needs a PPtr case. `sharpen_vignette_RRP` is not a scene Volume: load the
  profile by name.

## 3. rsf-game today

- Post = one `FullscreenMaterial` (`crates/rsf-game/src/lighting/post.rs:39`), WGSL
  `assets/shaders/rust_post.wgsl` (exposure, post exposure, LMS white balance, LogC contrast,
  lift/gamma/gain, saturation, Hable segments; `saturate` out). Bevy 0.20 schedules it in
  `Core3d`, `Core3dSystems::PostProcess`, before bevy's `tonemapping` (bevy_core_pipeline-0.20
  `fullscreen_material.rs:95`); camera `Hdr` + `Tonemapping::None` (`lighting/mod.rs:104-109`).
- Render graph = schedule-based `Core3d` (Prepass → MainPass → EarlyPostProcess → PostProcess,
  `bevy_core_pipeline/src/schedule.rs:69`). RRP lighting runs in MainPass before
  `main_opaque_pass_3d` (`rrp/lighting.rs:55-59`); pass dump copies `hdr_prepost` in PostProcess
  before `fullscreen_material_system::<RustPost>` (`fidelity_mode/passdump/render.rs:58-66`).
- HDR target: Bevy `ViewTarget` HDR = `Rgba16Float` (vanilla R16G16B16A16 too); ping-pong via
  `ViewTarget::post_process_write`. G-buffer = bevy deferred `Rgba32Uint` packing RT0..RT3
  (`rrp_gbuffer.wesl`); depth readable (`rrp/mod.rs:113-120`, reversed-Z infinite).
- Auto exposure: GPU histogram + async readback (`lighting/metering.rs`, 1-2 frame latency) → CPU
  `exposure.rs` → uniform; vanilla keeps it on GPU (`_AutoExposureTex`). Bloom's prefilter needs
  the exposure: pass the uniform, not a texture.
- No motion vectors, no TAA history, no jitter. `bevy_post_process` (bloom/dof/motion blur/auto
  exposure) and `bevy_anti_alias` are not enabled features (`crates/rsf-game/Cargo.toml:20-26`);
  their maths differ from PPv2/Amplify, so use them only as plumbing references.
- Fidelity: `post = true` only warns (`fidelity_mode/mod.rs:170`); `tools/fidelity/src/clientcfg.rs:54-65`
  marks ao/bloom/lensdirt/motionblur/sharpen/dof "off/not implemented".

Where a chain plugs in (all Core3d, per camera, `RrpCamera` only — not probe faces):
- SSAO: after the G-buffer + depth exist, before or after `rrp_lighting` depending on D1 (PostEffect
  = multiply the lit opaque colour; Amplify PostEffect also attenuates only opaque geometry, so
  before water/transparents: between `rrp_lighting` and the forward transparent pass, or as a
  multiplier input to `rrp_lighting.wesl`).
- Bloom: PostProcess, before `RustPost`: downsample chain from the HDR target, result bound into
  `rust_post.wgsl` (needs the post material to take a second texture: FullscreenMaterial binds only
  the screen + uniform → move `RustPost` to an own ViewNode-style system).
- Sharpen/vignette: PostProcess, after `RustPost` (second FullscreenMaterial ordered
  `.after(fullscreen_material_system::<RustPost>)`).
- FXAA: between `RustPost` and sharpen (vanilla's order).

## 4. Oracle captures

- **None on disk.** `out/fidelity/` does not exist (the 2026-10-30 out/ loss; memory
  `worktree-out-junction-delete`); the 2026-10-25 run `vanilla-20261025-1414` is gone, as is
  `out/client/visual/`. All captures ever taken were tier 1 (post-processing off except exposure/
  LUT/OverlayUber). There is no vanilla frame with bloom/AO/sharpen/vignette.
- Offline oracle: `shader-oracle reference` already runs vanilla's LUT bake + OverlayUber on our
  `hdr_prepost.exr` (`--post-input ours`). Adding the bloom passes (`_BLOOM_ON` keyword) and
  SharpenAndVignette to `refscene/post.rs` gives a no-client oracle for post maths with our
  inputs — the cheapest check for bloom/sharpen/vignette.
- Tier-2 capture needs: (1) `vanilla-session.sh` `--tier tier2` that swaps `RUST_ARGS` (line 49,
  hard-coded tier-1 `+effects.*`) for `+effects.ao True +effects.bloom True +effects.shafts True
  +effects.sharpen True +effects.vignet True` (launch `+` convars are saved into client.cfg:
  restore afterwards); (2) `data/fidelity/tier2.toml` from tier1 with `preset = "tier2"`;
  (3) `passes.toml` entries for intermediate targets: `ssao` (Amplify Apply output), `bloom`
  (Bloom Result), `post_pre_sharpen` (Overlay Output), `post_output`; matched by
  `shader-oracle runtime` shader ids since the release client has no markers (identify
  `Hidden/Amplify Occlusion/*`, BRP bloom, SharpenAndVignette in runtime.json); (4) export
  `--draws` must include the post draws' constants (they are few; add `consts-post:all`).
  (5) Also re-take a tier-1 baseline: every comparison table in FIDELITY.md is from deleted runs.
- One tier-2 capture also answers D3 (which passes the toggles enable, at which point in the frame,
  whether shafts do anything) without IL2CPP work.

## 5. Recommended port order

Size = rough new code (Rust + WGSL), excluding tests/oracle work.

| # | Effect | Why here | Size | Risk |
|---|---|---|---|---|
| 0 | Plumbing: own post node(s) replacing the single FullscreenMaterial (multi-input, ordered chain), volume params for bloom/S&V/LensDirt incl. texture PPtrs, `sharpen_vignette_RRP` load, tier-2 switches in fidelity | everything below needs it | ~300 | low |
| 1 | Vignette | one formula after the LUT, params known (`SharpenAndVignettePass.ConfigureSharpenVignette`); visible on every frame | ~60 | very low |
| 2 | Bloom (fastMode path: Prefilter4 / Downsample4 / UpsampleBox) + Uber composite (`_BLOOM_ON`/`_BLOOM_LOW`) + dirt | biggest tier-2 visual (sun, sky, specular, water glints); maths fully in managed code + DXBC; oracle-checkable offline | ~400 | low-med (DXBC from resources.assets) |
| 3 | Sharpen | single pass, user toggle; needs DXBC kernel | ~80 | low |
| 4 | SSAO (Amplify, Medium, half res, octa G-buffer normals, bilateral blur, distance fade, temporal filter) | strong contact darkening; needs depth+normals (have), history/MV for the filter (skip filter first) | ~900-1200 | med-high |
| 5 | FXAA (Post FX Stack p14) | tier 3 when `effects.antialiasing` = FXAA; standard FXAA 3.11 | ~150 | low |
| 6 | Lens dirt (after D2) | small if it is bloom dirt (done in 2); else LensDirtiness feature ~250 | 0-250 | low |
| 7 | Motion vectors + TAA (RustTemporalAntialiasing) / SMAA / motion blur | tier 3 only; MV pass for every material family is the real cost | ~1500+ | high |
| 8 | DoF, contact shadows | tier 3 / `graphics.*` toggles; DoF off in tier 2 | ~400 each | med |
| — | Sun shafts | only if a tier-2 capture shows a pass (D3) | ? | — |
| opt | LUT bake path (exact vanilla quantisation/interp) | only if post_output residuals point at it | ~150 | low |

## Open decisions (human)

- **D1 SSAO apply point.** Bundle says ApplyMethod 0 = PostEffect (Amplify: multiply lit colour,
  opaques only). Port it as PostEffect (exact) or fold it into RRP indirect lighting (cheaper,
  not vanilla)? Recommended: PostEffect, as data says.
- **D2 Lens dirt semantics.** Is `effects.lensdirt` the bloom dirt texture or the
  LensDirtiness feature? Needs a tier-3 capture toggling it, or tracing `RustCamera<T>`'s
  obfuscated update (Ghidra project for 26140533 rebuilt this session under `out/il2cpp/26140533/`).
- **D3 Toggle semantics / sun shafts.** Trace in IL2CPP (slow: obfuscated `RustCamera<T>` and
  feature overrides, pass `renderPassEvent`s set in obfuscated ctors) or take one tier-2 RenderDoc
  capture first? Recommended: capture first; it also gives the oracle.
- **D4 Tier-2 oracle source.** Extend `shader-oracle reference` post (bloom + S&V on our HDR,
  no client) before or instead of a live tier-2 session? Recommended: both — offline for maths,
  one live session for pass presence/order and SSAO.
- **D5 Temporal pieces.** SSAO's temporal filter, TAA, motion blur all need motion vectors +
  history. Accept non-temporal SSAO for tier 2 (vanilla filter on) or build MV first?
- **D6 Grading path.** Keep per-pixel grading (matches to SSIM 0.999) or switch to vanilla's LUT
  bake for exactness once bloom is composited in the same pass?
- **D7 Tier-2 toggles in rsf-game.** One `post = true` flag, or per-effect flags mirroring the
  client convars (`--effects.bloom` etc., read from `fidelity settings`)? Recommended: per-effect,
  so tier 3 maps 1:1.
- **D8 Re-baseline.** All captures were lost: re-run a tier-1 session before tier 2 so post
  deltas are not mixed with stale lighting numbers.

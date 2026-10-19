# 13 — Client visual data we don't read yet (post, pipeline, shaders, IL2CPP)

Scope (2026-10-19, client build 25903346, Unity `6000.3.15x1`): what vanilla's look depends on
that rsf-game doesn't read, ranked by expected fidelity gain. Covers post-processing and the
"Rust Render Pipeline" (§2), shader families still approximated and variant selection (§3),
IL2CPP feasibility (§4), and runtime-only values for RenderDoc (§5). Sky/TOD, weather, grass, water
and lighting are owned by separate agents; §1 only lists what this survey ran into for them.
First fidelity run: `out/fidelity/run1/compare/report.md` (ours is 0.26–1.28 EV dark; ΔE mean
15–21; view/FOV metrics also fail, so fix geometry before reading colour, per `docs/client/FIDELITY.md`).

Dumps (Facepunch content, gitignored, never commit): `out/client/visual/` (census, volume
profiles, renderer features, shader lists, `dxbc/`), `out/il2cpp/` (metadata strings, names by
topic, partial ISIL). Throwaway reader: scratchpad `vis/` crate (rsf-assets as a path dependency,
own target dir): `census <re>`, `dump <scripts>`, `ids <cab> <pathids> [full]`, `class <id>`,
`raw <file>`, `rawshaders <file>`.

## 1. Inventory of unread visual sources (bundle census by MonoBehaviour script)

| Source | Where | Count | Read by rsf-game | Owner |
|---|---|---|---|---|
| RRP `VolumeProfile` + Rust VolumeComponents (tonemap, exposure, grading, bloom) | content.bundle `CAB-e2446…` | 49 profiles; ToneMapping 18, AutoExposure 11, ColorAdjustments 27, LiftGammaGain 21, WhiteBalance 20, BRP_Bloom 17 | no | **this report §2** |
| `RustRendererData` + 24 renderer features | content.bundle | 5 renderers | no | §2 |
| RRP core shaders (DeferredLighting, Post FX Stack, BRP_Bloom, TAA, ClimateBlendLUTs, TOD Scattering) | `RustClient_Data/resources.assets`, `globalgamemanagers.assets` (no type trees) | 142 + 25 shaders | no; rsf-shader-dump reads bundles only | §3 |
| `RustRenderPipelineAsset` / `…GlobalSettings`, QualitySettings (47), GraphicsSettings (30) | `globalgamemanagers(.assets)`, tree-less | 1 MB + 2 managers | no; needs field layout | §4 |
| TOD_Sky, TOD_Components/Time/Scattering/Resources/Animation, SunSettings, VolumeClouds(+Config ×11, Cirrus, RadialWeather) | assetscenes `props.other` (+30 benchmark/test scenes) | 30 each | no (gradient sky, solar model at lat 0, `fidelity_mode/sun.rs:9`) | sky agent |
| Climate, ClimateOverlay, WeatherPreset ×10, TOD_WeatherManager | assetscenes `world`, content.bundle | 1 / 35 / 10 | no | sky agent |
| FoliageGrid, FoliagePlacement ×274, FoliageSpawn ×724, FoliageDisplacement(+Manager, RendererFeature), Grass | `world` scene, content.bundle | — | no grass at all | grass agent |
| OceanSettings, `Rust.Water5.OceanSpectrumSettings` ×3, WaterSystem, WaterCamera, WaterRendererFeature, OceanVariantMaterial, `Nature/Water/Ocean` (5 passes, 90 variants) | content.bundle, scenes | — | placeholder plane (`world/water.rs:1`) | water agent |
| RenderSettings (104) ×62, LightmapSettings (157) ×62, ReflectionProbe (215) ×3, `Hidden/ReflectionProbeEx/*` sky shaders | scenes; resources.assets | — | no | lighting agent |
| AmbientLightLOD ×68,569, LightLOD ×4,220, LightEx ×1,843, Light (108) ×71,336 | scenes | — | no lights drawn | later |

## 2. Post-processing and the "Rust Render Pipeline"

**What RRP is.** A Facepunch Scriptable Render Pipeline on Unity's RenderGraph, not URP/HDRP and
not the built-in pipeline. Metadata names: `RustRenderPipeline`, `RustRenderPipelineAsset`,
`…Settings`, `…GlobalSettings`, `…Camera`, `…Object`, plus `BuiltinRenderPipeline`,
`RenderPipelineSwitchNode` and `RenderPipelineType` (both pipelines are kept; the debug text
"Rust Render Pipeline" names the active one). Namespace `Rust.RenderPipeline.Runtime`. Post uses
SRP `Volume`s (828 in scenes) with `VolumeProfile`s whose names end `_RRP`; the PPv2 stack
(`PostProcessLayer` ×43, `PostProcessVolume` ×1,029, `PostProcessProfile` ×42) is the
built-in-pipeline path.

**DefaultRustRenderer feature order** (`out/client/visual/default-renderer-features.txt`):
1 SpatialEnvironmentVolume, 2 Decals, 3 PostOpaqueDepth, 4 Water, 5 Atmosphere, 6 VolumetricClouds,
7 VolumetricFog, 8 PostSubsurface, 9 Viewmodel, 10 DeployGuide, 11 FoliageDisplacement,
12 ContactShadows, 13 DoF, 14 SSAO, 15 AtmosphereVolume, 16 Binocular, 17 Cathode, 18 LensDirtiness,
19 GeometryClipmapTerrainDepthPrepass, 20 TerrainHole, 21 Coverage, 22 NightLight, 23 Flashbang,
24 Outline. (Others: SkinViewer, Paintable, PlayerPreview, SkinViewerViewModel renderers.) Feature
settings: `out/client/visual/rendererfeatures.txt`.

**Gameplay profiles:** `main_base_RRP` plus one `main_biome_{arid,temperate,tundra,arctic,jungle,
deepsea}_RRP` per biome (presumably weighted by Climate; the blending code is IL2CPP), and
`sharpen_vignette_RRP`, `building_exposure_RRP`, `water_RRP`, `cold/hot/hurt/…`.
Values (`out/client/visual/main-profiles.txt`; `ov` = override set):

| Component | main_base_RRP | temperate | arid |
|---|---|---|---|
| AutoExposure | type 0, min −0.75 EV, max 5 EV, speedUp 1000, speedDown 5; compensation 1 and filtering 50–95 % not overridden | — | — |
| BRP_Bloom | intensity 0.15, threshold 1.5, diffusion 6, clamp 15, anamorphic 0.2, fastMode, dirt intensity 5 (dirt tex) | — | — |
| DoF (DepthOfFieldVolumeComponent) | aperture 13.16, focal length 4.4, enabled (user toggle) | — | — |
| ChromaticAberration | intensity 0 | — | — |
| WhiteBalance | — | temperature 9 | temperature 1 |
| ColorAdjustments | — | contrast 2, saturation 6, postExposure 0.5 | contrast 4, saturation 10, postExposure 0.5 |
| ToneMapping | — | mode 4, toe 0.01/0.2, shoulder 0.4/1.5/angle 1, gamma 1 (not ov) | mode 4, shoulder 0.3/1.4 |
| LiftGammaGain | — | lift (0.9988, 0.9936, 1, w 0.0089), gamma (1, 0.8954, 0.8819, 0) | lift (1,1,1, w 0.0091), gamma (1, 0.9202, 0.9064, w −0.0091) |
| SharpenAndVignette (`sharpen_vignette_RRP`) | sharpen 0 (user toggle), vignette 0.08, roundness 1, smoothness 1, black | | |
| `building_exposure_RRP` | AutoExposure compensation 2.25, min 1, max 5, filtering 1–6.18; Bloom 3 at threshold 0.9 | | |

Reading: the toe/shoulder fields are PPv2's Hable "Custom" curve inputs (`HableCurve` is in the
metadata; PPv2's `Lut2DBaker` in content.bundle has `TONEMAPPING_{NEUTRAL,ACES,CUSTOM}`). Mode 4
is outside PPv2's 0–3 enum, so Rust extended it: confirm the curve from the RRP shader or a
capture. RRP's `Post FX Stack` (20 passes) has keywords only for FXAA, screen overlay, chromatic
aberration, sharpen, bloom: no tonemap or grading keywords, so grading is almost certainly a
LUT (`Hidden/ClimateBlendLUTs` exists, and research/12 counted 2 Texture3D LUTs). Tier 1 turns
off the user toggles (AO, bloom, sharpen, vignette, DoF, AA), but exposure, tonemapping and
grading stay on in vanilla, while rsf-game runs fixed `EV100_BLENDER` + TonyMcMapface
(`fidelity_mode/mod.rs:148-153`, `view.rs:84-101`). That mismatch is the likeliest single cause
of the 0.3–1.3 EV and the saturation gap.

## 3. Shaders

**Families still guessed in rsf-game:**

| Family | Guess | Ref | Exact source available |
|---|---|---|---|
| Lighting model (all opaque) | Bevy PBR BRDF, ambient 80, env from a generated gradient cubemap, sun 8000 lx | `view.rs:76-101`, `sky.rs` | RRP `Hidden/RustRenderPipeline/DeferredLighting` (4 passes; `_SHADOW_FILTER_*`, `_SOFT_CASCADE_BLEND`) + `…/DeferredIndirectLighting`, in resources.assets |
| Tonemap / grading / exposure | TonyMcMapface, fixed EV | `fidelity_mode/mod.rs:148` | §2 values + `Post FX Stack`, `ClimateBlendLUTs`, `BRP_Bloom` |
| Blend 4-Way / Blend Layer height blend | `pow(saturate(v·(1+h)·factor·0.5), falloff)` | `assets/shaders/rust_surface_layers.wesl:56-74` | Blend Layer PS reads `cb0[257].xyz` (`docs/client/FIDELITY.md:208-212`) |
| Detail overlay metal/smoothness | lerp by mask × params | `rust_surface_layers.wesl:45-50` | Rust/Standard DXBC (`_DETAILLAYER_ON`) |
| Terrain | from *Terrain Blend*'s disassembly, assumed shared with the terrain shader | `terrain/config.rs:4`, `rust_terrain.wesl:1-9` | `Rust/Standard Terrain` itself: 7 passes, 344 variants extracted to `out/client/visual/dxbc/Rust_Standard_Terrain` |
| Foliage | `_BaseColor` unread, translucency as diffuse transmission | `material/foliage.rs:12` | Core/Foliage DXBC; report: 0.3 % fully mapped |
| Terrain Blend family | 0.8 % fully mapped (`_TERRAINLAYER_ON` 372, secondary detail 337) | `out/client/material-report.txt:11` | DXBC |
| Sky, clouds, water, fog | gradient / none / placeholder | `sky.rs`, `world/water.rs` | TOD Skybox/Atmosphere/Cloud*, `Nature/Water/Ocean`, `Hidden/Time of Day/Scattering` (extracted under `dxbc/`) |
| fallback (2,096 mats, 21 % mapped) | first albedo slot | `material/fallback.rs` | particles/decals mostly |

**Is rsf-shader-dump enough?** For bundle shaders, yes: every variant's DXBC, fxc
disassembly and the `m_CommonParameters` name table. It is blind to the 167 shaders in
`RustClient_Data` (no type trees there), which hold every RRP pass. Fix verified here: borrow the
Shader (class 48) type tree from any bundle Shader (same Unity version) and read the tree-less
objects with it. `vis rawshaders` decoded all 167 names, passes and keyword lists (blobs inline,
e.g. DeferredLighting 133 KB). `resources.assets` also carries its own `Rust/Standard` with
keywords the bundle copy lacks (`_COLORIZELAYER_ON`, `_SHOREWETNESSLAYER_ON`,
`_DETAIL_ADDITIONAL_BLEND_SETTINGS_ON`, `_RELIEF`): check which copy materials actually bind.

**Variant selection (Unity 6 layout, seen in `Rust/Standard`):** per shader `m_KeywordNames` +
`m_KeywordFlags`; per pass `m_NameIndices`; per stage program `m_SerializedKeywordStateMask`
(the keyword indices that stage knows), `m_PlayerSubPrograms[tier][i]` = {`m_BlobIndex`,
`m_KeywordIndices`, …} and `m_ParameterBlobIndices[tier][i]` (variant constant-buffer layout).
At runtime Unity masks the enabled (material + global) keywords to the stage's state mask and
looks up the subprogram whose keyword set matches exactly (a stripped set falls back to the
closest). rsf-assets decodes the indices; `rsf-shader-dump --keywords` is a *superset* filter
(`extract.rs:168-174`), and nothing applies the state mask or exact match. The per-variant
parameter blobs are being added now (`crates/rsf-assets/src/shader/{program,params}.rs`,
in progress in another session). Global keywords set by the pipeline (`SHADOWS_SCREEN`,
`LIGHTPROBE_SH`, `_SHADOW_FILTER_*`) are runtime state (§5).

## 4. IL2CPP client code

| Check | Result |
|---|---|
| `global-metadata.dat` header | `AF 1B B1 FA` (plain magic, not encrypted), version **39** (0x27) |
| Cpp2IL `2022.1.0-pre-release.21` (GitHub release, 2026-02-22; adds metadata v35/38/39) | loads metadata + `GameAssembly.dll` (codereg `0x18ECD61D0`, metareg `0x18FB2A1E0`), maps 712,200 methods |
| Cpp2IL writers | `diffable-cs`: NRE in `ParameterAnalysisContext.ToString`; `dll_empty`: IndexOutOfRange copying properties; `stablenamer`: IndexOutOfRange in `Il2CppPropertyDefinition.RawPropertyType` (v39 property records or obfuscator junk); `isil`: dies on a nested type's file name (>255 chars, an NTFS per-name limit; `LongPathsEnabled` is already 1) after 598 files (`out/il2cpp/isil/`) |
| Il2CppInspectorRedux 2026.2 (CLI and Legacy CLI) | needs .NET 10; only 8/9 installed, and the runtime isn't from an allowed source |
| Il2CppDumper v6.7.46 (2024) | supports metadata only up to v29–31; not tried |
| Obfuscation | 327,425 of ~550k identifiers are `%` + 40 hex (keyed: no unsalted SHA-1 match for `Update`, `.ctor`, …); `-fake-N` decoy types. **Readable:** most type names and every Unity-serialized field name; **hashed:** methods and non-serialized members |

Tools ran on copies in `out/il2cpp/input/` and never touched the install. Verdict: a type and
field skeleton is feasible but blocked by tool bugs. Method bodies would be x86 under hashed
names, so porting code from them (TOD update, Climate blending, grass placement) is
disassembly reading, not decompiling. Low ROI next to the data and DXBC routes. Readable class
names the other agents can search (`out/il2cpp/names-by-topic.txt`, buckets: sky 1,274, weather
326, grass 69, water 325, post 251, pipeline 387, lod 182, lighting 231):

- Sky: `TOD_Sky`, `TOD_Components`, `TOD_Time`, `TOD_Scattering`, `TOD_Resources`, `TOD_Camera`,
  `TOD_WeatherManager`, `TOD_{Cycle,World,Atmosphere,Day,Night,Sun,Moon,Star,Light,Stars,Cloud,
  Fog,Ambient,Reflection}Parameters`, `TOD_*Type` enums, `SunSettings`, `VolumeClouds*`,
  `AtmosphereRendererFeature`, `Climate`, `ClimateParameters`, `ClimateOverlay`, `WeatherPreset`.
- Grass: `FoliageGrid`, `FoliageGridBatch`, `FoliageCell`, `FoliageGroup`, `FoliageLayer`,
  `FoliagePlacement`, `FoliageSpawn`, `FoliageRenderer`, `FoliageShadows`, `FoliageCollectJob`,
  `FoliageReadbackJob`, `Grass`, `GrassCombineType`, `DetailMesh(CombineType)`, `Decor*`/`PlaceDecor*`.
- Water: `WaterSystem`, `WaterSystemJobs`, `Rust.Water5`, `OceanSettings`, `OceanSpectrumSettings`,
  `OceanParameters`, `OceanOverrides(DeepSea)`, `OceanSimulationJobs`, `OceanTraceJob`,
  `WaterQuality`, `WaterCamera`, `WaterBody(Type)`, `WaveLayer`, `OceanVariantMaterial`.

## 5. Runtime-only values (RenderDoc) vs pinned statically

| Value | Static? | How |
|---|---|---|
| Volume parameters (exposure range, tonemap curve inputs, grading, bloom, vignette) | **yes** (§2) | bundle VolumeProfiles |
| Renderer feature list and order | **yes** | RustRendererData |
| Shader maths of every RRP pass and material variant | **yes** once rsf-shader-dump reads `RustClient_Data` (§3) | DXBC + fxc |
| Sky/TOD, weather, ocean, foliage *settings* | yes | other agents' dumps |
| Current auto-exposure value per scene | no | 1×1 exposure texture after the histogram pass |
| Final grading LUT (biome-blended) and which tonemap curve mode 4 is | no (partly from DXBC) | LUT texture bound to `Post FX Stack` |
| Biome volume weights at the camera; Climate/weather blend state | no | Volume stack is code (IL2CPP) |
| Sun direction/colour/intensity, ambient SH (`unity_SHA*`), TOD scattering globals, fog, wind, `_Time` | no | global cbuffers of the DeferredLighting / sky draws |
| Reflection probe cubemap (TOD renders its own; `ReflectionProbeEx/*` shaders) | no | capture the cubemap |
| Pass order inside RenderGraph, render-target formats (HDR?), resolution scale | no | `actions.json` from `tools/fidelity/rdc/export.py` |
| Enabled global keywords per draw (shadow filter, SH, instancing) | no | per-draw shader bound → match blob |
| Shadow cascades/distance (QualitySettings, tree-less) | possible statically from Unity's known class layout | or capture |
| Grass instances (positions, density) | no (jobs/compute at runtime) | instance buffers |

## 6. Ranked plan (items 3, 7, 8, 9)

| # | Source → work | Expected gain (metric, scenes) | Effort | Depends on |
|---|---|---|---|---|
| 1 | Volume profiles → RRP-style post in rsf-game: auto-exposure (min −0.75/max 5 EV, histogram 50–95 %), postExposure +0.5 EV, white balance, contrast/saturation, lift/gamma/gain, Hable custom curve, replacing TonyMcMapface | `exposure_ev` (−0.26…−1.28 → near 0) and `de_mean` on all 5; largest on beach_evening and beach_sea | M (~500 LOC Rust/WGSL; PPv2 maths are open) | biome weights (sky agent's Climate), #4 to confirm mode 4 |
| 2 | rsf-shader-dump reads `resources.assets`/`globalgamemanagers.assets` (donor Shader tree; shown working in `vis rawshaders`) | enables 3–4; no metric alone | S (~80 LOC) | none |
| 3 | Port RRP DeferredLighting + DeferredIndirectLighting (BRDF, shadow filter, ambient/reflection) over Bevy PBR | `de_mean`, `de_p95` everywhere; terrain/rock tone in hill_slope, spawn_square | L | 2; SH/probe from sky agent or #4 |
| 4 | RenderDoc session on the 5 tier-1 scenes: exposure value, grading LUT, SH, sun, pass order, keyword sets | pins #1/#3 exactly; makes the allow-list honest | M (user-run; scripts in `tools/fidelity/rdc/`) | user launches client |
| 5 | Exact variant selection in rsf-assets (state mask + exact match + closest fallback), per-variant params (in progress) | correctness of every DXBC port | S | none |
| 6 | Terrain shader vs `Rust/Standard Terrain` DXBC (not Terrain Blend) | `de_mean`, `ssim` hill_slope, spawn_square, beach_inland | M | 5 |
| 7 | Blend 4-Way/Layer height curve + detail overlay from DXBC (`cb0[257]`) | `de_p95` on rocks/monuments (spawn_square, beach_sea rocks) | S–M | 5 |
| 8 | Foliage `_BaseColor`, translucency, tint, wind from Core/Foliage DXBC | `de` on bushes/trees, beach_inland | S | 5 |
| 9 | Unity built-in QualitySettings/GraphicsSettings by known layout (shadow distance, cascades, lodBias, LOD levels) | `edge_f1`/`ssim` (shadow edges, LOD pop) | S–M | none |
| 10 | IL2CPP: patch Cpp2IL's v39 property read, or a small v39 metadata reader for a type → field listing (RRP asset layout) | indirect (RRP asset/QualitySettings fields) | M; method bodies stay hashed x86 | none |

Owned elsewhere, for completeness: sky/TOD + clouds (sky ΔE, `exposure_ev`), grass
(`ssim`/`edge_f1` on beach_inland, hill_slope), ocean (ΔE in beach_sea/beach_evening).

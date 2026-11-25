# VolumeClouds (client 26140533): config blending, globals, render path

> Archived 2026-11-24: client-render trace record, idle since Oct 29; cited by rsf-game sources.

Traced in the client IL2CPP (Ghidra server, `tools/il2cpp`); decompiles live under
`out/il2cpp/26140533/trace/clouds/` (never tracked). Checked against our port in
`crates/rsf-game/src/sky/clouds/` (already implemented): this report says what the client does
and where the port differs.

## Summary

> Correction (2026-10-25 runtime trace, tools/il2cpp/tracer): the client uploads
> `_VerticalProfileBottomOffset` 0.55, so "never lerped, stays 0" below is wrong; and this
> client's quality uploads `_StepCount` 64. The weather-map kernels never got
> NoiseOffsets.Random values (traces of 2026-10-25 and -27, against rsf-server): cloud maps (0,
> 0, 0), cirrus maps their config's serialized offsets.

- Climate picks one VolumeCloudsConfig, cirrus config and storm (radial) layer per weather preset
  with a xorshift32 of that preset's weather seed (`% len`), falling back to Climate's default
  arrays. VolumeClouds lerps the previous and target configs every frame at Climate's blend
  weight into a working config made by `ScriptableObject.CreateInstance`.
- **VerticalProfileBottomEnd is never lerped.** The working config keeps the constructor value 0,
  so `_VerticalProfileBottomOffset` = 0 in normal play. Our port lerps it.
- The wind scroll clock is synced to the server: `Environment.engineTime` plus the
  realtimeSinceStartup that has passed since the message arrived. The client integrates wind × dt
  from clock 0, so vanilla's scroll offsets can be reproduced. Confirmed by runtime traces 1 and 2:
  in every scene, detail ÷ wind is the same in x and y (to 1e-5) and grows 1:1 with wall time. With
  rsf-server that clock is the director's sim time. The director now pins `engineTime` per scene
  (scene key `engine_time`, default 120 s), and `sky/clouds/scroll.rs` uses the same clock.
- The cloud shadow map is 256², `_StepCount` = **8** (our TODO says 32). It uses an ortho box of
  ±30000 with near/far 0/2R. The eye sits on the R+2500 sphere along the light from (cam.x, R, cam.z).
- The march step count depends on the per-frame client quality setting: Low 64/64, Medium 82/82,
  High/Ultra 100/64. The 4×4 block reprojection runs a fixed 16-entry offset table.
- Both shader property-id maps (`VolumeClouds+%97e46708` statics and the pass statics
  `%1608b083+%f98a5ab2`) were decrypted with `out/il2cpp/tools/declit.py`. Every name matches the
  earlier capstone maps (`out/il2cpp/clouds/pidmap{,2}.json`), with no conflicts.

## Config selection and blending

Climate.Update (around 0x183a85f10, the VolumeClouds block) does this:

1. `Climate.GetPresetVCloudConfigs` (0x183a8bc30) runs for (prev preset `Climate+0xf8`, seed
   `+0xbc`) and for (target preset `+0xd0`, seed `+0xc0`):
   - `x ^= x<<13; x ^= x>>17; x ^= x<<5; idx = x % len`.
   - The arrays are `WeatherPreset.VolumeCloudsConfigs` (else `Climate.DefaultCloudConfigs`),
     `VolumeCloudsCirrusConfigs` (else `DefaultCirrusConfigs`) and `VolumeCloudsStormLayers`
     (no default, so null).
   - Our `clouds::settings` takes `.first()`. That is only right when the array has one entry, and
     it is wrong for the default arrays if they hold several.
2. Override cases:
   - Normal: from = prev config, to = target config, `VolumeClouds+0xc0` (t) = Climate+0xb8 (the
     weather blend), UseRandomOffsets = 1. `NoiseOffsets.Random(seed)` for prev/target is stored
     at VC+0x44 and VC+0x5c (24 bytes each).
   - Override: from = to = override, t = 1, random offsets off. The override is either
     `AllCloudConfigs[preset(+0xe8).OverrideCloudConfig]` (index ≥0 and < len), or else
     `VolumeCloudsConfigs[0]` of the Climate+0x138 preset (the convar/override preset).
   - Deep sea: from = DeepSeaCalmWeather cfg[0], to = DeepSeaWipeWeather cfg[0], t = local blend.
     A separate DeepSeaPortalConfig/Lerp (VC+0x38/+0x40) is lerped on top afterwards.
3. Setters (each also bumps a change counter that triggers weather-map regeneration):
   - from 0x18239ad40 (VC+0x80), to 0x182371110 (+0x88)
   - radial 0x18238a7e0 / 0x1823941c0 (+0x98 / +0xa0)
   - cirrus 0x182370f60 / 0x18239e890 (+0xb0 / +0xb8)

VolumeClouds per-frame selection (0x182381fd0, called from LateUpdate):

- Each side falls back to DefaultConfig / DefaultCirrusConfig.
- `EvalColorScales` (0x18239a730) runs on each side with its preset:
  - sun = alpha of `SunColorScale` gradient at clamp(zenith/90). The preset's
    `VolumeCloudsSunColorScale` replaces it when ≥0.
  - ambient = alpha of `AmbientColorScale` at the same t.
  - moon = alpha of `MoonColorScale` at clamp((zenith−90)/90). The preset's
    `VolumeCloudsMoonColorScale` replaces it when ≥0.
  - zenith = TOD_Sky+0xc8. Results go to config +0xec/+0xf0/+0xf4.
- Lerp rule: if both sides are valid, working = `VolumeCloudsConfig.Lerp(from, to, t)`
  (0x1846abee0). If only one is valid, working = `Copy(that one)` (0x1846aae90). The cirrus pair
  is treated the same way.
- `Lerp` clamps t to [0,1] and lerps every scalar, including the three evaluated colour scales.
  - WindVector uses Vector2.Lerp. HorizonBuffer uses the unclamped t.
  - Not lerped: WeatherLayer and the gradients (the weather map is lerped on the GPU), and
    **VerticalProfileBottomEnd (+0xc8)**. `Copy` does copy +0xc8, but normal flow always takes the
    Lerp path (both sides fall back to DefaultConfig).
  - The working instance is created by the lerp-state init (0x1890003f0, `CreateInstance`). The
    VolumeCloudsConfig constructor (0x1846ac930) leaves VPBE at 0. Its other defaults:
    Billows 1, BillowsGamma 2, BFC 0.45, Wisps 1, WispsGamma 2, WFC 1, DTDC 0.25, DTHT 0.3,
    Density 0.05, DensityCurve 0.4, WDS 0.3, MS 1/0.5/1/0.01, Ecc 0.6/0.2/0.9/0.2, AmbSat 0.6,
    Haze 1/0.035, Wind (0,1), VPTE 1, VPBS 1, CloudTypeTop 1.
- After the lerp, LateUpdate applies the Climate+0x138 preset's `VolumeCloudsSunColorScale` /
  `MoonColorScale` (≥0) onto the working config: the `weather.vclouds_*_color_scale` convar
  layer. Our port applies only the per-preset override.

## Per-frame globals

Shader.SetGlobal* in `VolumeClouds.LateUpdate` (0x18236b650), W = working config:

| Global | Value |
|---|---|
| `_VolumeCloudsGroundRadius` | VC.GroundRadius (set before the enabled check) |
| `_VolumeCloudsSunColorScale` / `MoonColorScale` / `AmbientColorScale` | W +0xec / +0xf0 / +0xf4 (after the override above) |
| `_VolumeCloudsMoonSaturation`, `_VolumeCloudsAmbientSaturation` | W.MoonSaturation, W.AmbientSaturation |
| `_VolumeCloudsWindVector` | (W.Wind.x, W.Wind.y, 0, 0) |
| `_TOD_LerpValue` | TOD_Sky+0xc4 |
| `_VCloudsSunContrast`, `_VCloudsSunFogginess` | VC.SunColorApplyContrast / ApplyFogginess as 1.0 or 0.0 |
| `_VolumeCloudsWeatherScrollOffset` | (sw.x, sw.y, 0, 0), see below |
| `_VolumeCloudsWeatherMapScale` | VC.WeatherTextureScale × 1e-4 |
| `_VolumeCloudsWeatherMap` | weather RT (0x18239c7a0 creates the RTs, clamp/bilinear) |

Scroll: the clock is `Time.time` when not playing (or when a Client-side virtual check is true).
In normal play it is `realtimeSinceStartup − (EnvSync.s4 − EnvSync.s8)`. EnvSync's Load stores
realtime-at-receipt (s4) and an Environment float (s8, almost certainly `engineTime`). Each frame,
with `dt = clock − last` (last starts at 0):

- `detail += W.wind·dt`
- `sw -= W.wind·dt·0.0003`

Our `update_clouds` matches this formula but starts from 0 at local start.

March parameters (cmd.SetComputeFloat/Int on the march kernel, `VolumeCloudsDrawPass` 0x18244c760
and 0x18244db60). Names come from the decrypted pass id map:

- **Direct copies of W:** `_Billows`… `_DetailTypeHeightTransition`, `_Coverage`=CoverageScale,
  `_DensityScale`, `_DensityCurve`, `_WispsDensitySoftening`, `_CloudTypeTop/Bottom`,
  `_WindShear`, `_HorizonBuffer`, `_Absorption`, `_MSIntensity/Absorption/DepthFalloff/MinDepth`,
  `_AmbientScatteringFalloff`, `_CloudHazeDensity`, `_CloudHazeHeightFalloff`.
- **Packed vectors:**
  - `_Eccentricity` = (SunEcc1, SunEcc2, MoonEcc1, MoonEcc2)
  - `_ScatterBrightnessContrast` = (DirectBrightness, DirectContrast, AmbientBrightness, AmbientContrast)
- **Vertical profile:** `_VerticalProfileTopOffset`=VPTopStart, `TopScale`=VPTopEnd,
  `BottomOffset`=VPBottomEnd (so 0, see above), `BottomScale`=VPBottomStart.
- **Scaled component values:** `_DetailScale` = DetailNoiseScale × 1e-3,
  `_CirrusWeatherMapScale` = CirrusWeatherTextureScale × 1e-4, `_MipDistance` = MipDistance.
- **Cirrus:** `_CirrusOpaqueness/Absorption/Eccentricity` from the working cirrus config.
- **Scroll:** `_DetailScrollOffset` = VC+0x1ec/0x1f0 (the detail accumulator).
- **Step counts:** `_StepCount`/`_StepCountLow` = Low 64/64, Medium 82/82, else (High/Ultra)
  100/64. `QualityLevel` (VC+0x1a0) is overwritten every frame from a client settings static
  (0x182732e90). Off = 0 also stops Climate from feeding configs.
- **Per-dispatch:**
  - `_RenderType` = isReflection
  - `_SizeDivisor` = blocks (1 for reflections)
  - `_CurrBlockOffsetX/Y` = offset table[frame], or 0 when reflection or blocks < 2
  - `_OutputImage`, `_CloudDepthBuffer`, `_OutputImageSize`
  - `_CamPos`, `_CamProjInv`, `_BlueNoise`, `_BlueNoiseOffset`

Shadow pass (`VolumeCloudsShadowPass`, class `%c9ee6272`, function around 0x1864deb52; its .cctor
0x1864e6ae0 sets size 256 and steps 8):

- The cmd SetGlobalFloat calls set `_VolumeCloudsShadowDensityScale` = W.ShadowDensityScale and
  `_VolumeCloudsAtmosphereShadowDensityScale` = W.AtmosphereShadowDensityScale.
- The march parameters are shared (it calls 0x18244c760), with `_StepCount` = 8.
- Dispatch is (256/8+1)² = 33².
- `_CloudShadowViewProj`:
  - o = (cam.x, GroundRadius, cam.z) in the planet frame.
  - D = the TOD_Sky+0x130 vector.
  - t = the smaller root of |o + tD| = R+2500. P = o + tD.
  - Rotation = LookRotation(−D). Projection = Ortho(±30000, ±30000, 0, 2R).
- `_CloudShadowNearFar` = (0, 2R).

Atmospheric scattering pass (`VolumeCloudsAtmosphericScatteringPass`, "VClouds Atmospheric
Scattering" / "Cloud Layer Atmospheric Scattering"):

- `_CloudHazeDensity` = W.HazeDensity, or 1 with no config.
- `_CloudHazeHeightFalloff` = W.HazeHeightFalloff.
- `_RenderType`.
- Dispatch at `VC.AtmosphericScatteringResolution`/8+1. Output is `_FarFieldAtmosphere`.

## Render path

`VolumeCloudsRendererFeature` (0x184f12d90 creates the passes, 0x184f12660 enqueues them in this
order):

1. **ShadowPass** (event 5): 256² "Volume Clouds Shadow Map".
2. **DrawPass** (event 8, sub 2): the march compute "Volume Clouds Draw" (record 0x1824478d0,
   execute 0x182442f30).
   - Low-res output: (w/8+1, h/8+1) groups over the low-res target. Reflections dispatch 17×17.
   - Each frame renders one texel of every 4×4 block. Block offsets cycle through this table
     (VolumeClouds static +0xd8, from its .cctor), as (x,y):
     (0,1) (3,2) (0,2) (1,1) (0,0) (1,3) (1,0) (1,2) (2,3) (2,2) (3,1) (0,3) (2,0) (3,3) (2,1) (3,0).
3. **UpscalePass** (event 8, sub 3): "Volume Clouds Upscale" → "Volume Clouds Upscaled Image",
   with `_SizeDivisor`, `_FirstFrame`, block offsets, `_ReprojectionMatrix`, `_PrevOutputImage`,
   `_LowResBuffer` and `_FrameCount`. This is temporal reprojection: the full-res history is
   updated where the block was marched and reprojected elsewhere. Kernel maths: see
   `clouds-upscale-kernel.md`.
4. **AtmosphericScatteringPass** (event 8, sub 4): far-field haze texture.

Weather maps (`VolumeClouds.d2ddf9e6` 0x18239cf00, a command buffer called at the end of
LateUpdate):

- Regenerated when a change counter moves. There is a GPU lerp of source and target maps
  (`_LerpSourceImage/_LerpTargetImage/_LerpT` → `_LerpedWeatherTextureCopy`).
- The cirrus map goes to `_CirrusWeatherMap`.

Composite: the upscaled image is bound as `_VolumeCloudTex` (reflections: `_VolumeCloudReflTex`)
and drawn by `Rust/CloudDisplay` in the transparent pass, after the sky and opaque passes. The
composite shader maths was not traced here.

## Evidence

| What | VA |
|---|---|
| LateUpdate | 0x18236b650 |
| config select/lerp | 0x182381fd0 |
| EvalColorScales | 0x18239a730 |
| Config.Lerp / Copy / ctor | 0x1846abee0 / 0x1846aae90 / 0x1846ac930 |
| lerp-state init (CreateInstance) | 0x1890003f0 |
| OnEnable / state reset | 0x1823947d0 / 0x182374350 |
| quality refresh | 0x182386dd0 (reads 0x182732e90) |
| weather RTs | 0x18239c7a0 |
| weather command buffer | 0x18239cf00 |
| Climate picker | 0x183a8bc30 |
| Climate.Update VolumeClouds block | 0x183a85f10–0x183a8631f (`out/il2cpp/clouds/climate_update.txt`) |
| draw pass march params / lighting params / execute | 0x18244c760 / 0x18244db60 / 0x182442f30 |
| shadow pass / cctor | around 0x1864deb52 / 0x1864e6ae0 |
| renderer feature | 0x184f12d90, 0x184f12660 |
| id cctors | 0x1823a0660 (VolumeClouds statics), 0x1816d7dc0 (pass statics) |
| decrypted id maps | `trace/clouds/pid_vc.json`, `pid_pass.json` |
| EnvSync load (clock) | 0x1826b4380 |

Many same-sized sibling methods are obfuscator decoys: they read id slots that no .cctor sets, or
they decrypt to garbage strings. Treat a method as real only when its ids are in the decrypted maps.

## What we need to implement

These are deltas against `crates/rsf-game/src/sky/clouds`:

1. Set `_VerticalProfileBottomOffset` = 0, not the lerped VerticalProfileBottomEnd (`globals.rs`
   `config`). Verify against a capture's march cbuffer first.
2. Shadow kernel: `SHADOW_STEPS` = 8. Build the shadow view from the R+2500 sphere hit as above,
   not `SHADOW_CENTRE`.
3. Step counts per quality: 64/64, 82/82 or 100/64. Read the capture's `_StepCount` to learn
   which quality vanilla ran.
4. Done (2026-10-27): scroll clock = engineTime + time since receipt (`scroll.rs`).
5. Config pick: xorshift32(seed) % len, including the default arrays. Add storm layers from
   `VolumeCloudsStormLayers` (radial weather), which we don't render yet.
6. Apply the post-lerp convar colour-scale override (`weather.vclouds_sun/moon_color_scale` ≥0),
   the OverrideCloudConfig index and the override-preset config (t = 1).
7. Done (2026-10-28): 4×4 temporal reprojection with the offset table (`temporal.rs`,
   `rust_clouds_upscale.wesl`; clouds-temporal.md). The shadow matrices follow the capture-fitted
   convention in `globals.rs::shadow`.

## Open questions

- The sign/frame of the TOD_Sky+0x130 vector (light vs sun direction, toward or away from the
  light). Settle it by comparing with a captured `_CloudShadowViewProj`.
- Which client setting static feeds QualityLevel (the `%adc2b2d1…` class, static +0x4a4).
- Where `WeatherPreset.VolumeCloudsAtmosphericHaze` / `VolumeCloudsSkyOcclusion` are consumed
  (not seen in the VolumeClouds paths traced).
- Who samples `_CloudShadowMap` (deferred lighting/terrain shaders), and the upscale kernel's
  reprojection maths. Both are shader-side and were not traced.
- `declit.py` misses literals whose comma follows a line break (`SL_x\n ,key`). The scratchpad
  copy with `SL_(\S+?)\s*,` recovered the fourth pass name.

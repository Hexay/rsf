# Ocean globals set by client code (build 26140533)

> Archived 2026-11-24: client-render trace record, idle since Oct 29; cited by rsf-game sources.

Traced in the client IL2CPP (`tools/il2cpp`, Ghidra). Property names are decrypted literals (the
`%2a27ecf9` LCG helpers; `out/il2cpp/tools/declit.py` gives the same names). Scene values come from
`out/client/water/beh-WaterSystem.txt` and `out/client/water/census.txt`.

## Summary

- **Primary** = TOD's directional light (`TOD_Sky` Components.LightSource, so the sun by day and the
  moon by night): `light.color.linear * light.intensity`, with the intensity applied as a **linear**
  factor. This matches our "sun", provided our sun is also colour.linear x I (see Differences).
- **Ambient** = `TOD_Sky.AmbientColor.linear`, a TOD colour lerped between the night and day
  `AmbientColor` gradients. It is **not** SH band 0, and no AmbientMultiplier is applied. The Ocean
  PS reads it only in the back-face and underwater paths, so above-water pixels never use it.
- **Reflection probe** = WaterSystem's own `ReflectionProbeEx` cube, not RenderSettings' or TOD's
  reflection: 256 px, HDR, cleared to solid black, near 25, far = the TOD dome's scale. Before each
  render the dome is moved onto the probe camera and scaled to 0.95 x far. It re-renders every
  `ProbeUpdateInterval` = 1 s, time-sliced. `_Water_ReflProbe_HDR` = (1, 1, 0, 0).
- **Tessellation**: `_TessellationLODMultipliers` = `Rendering.TessellationQuality[water.quality]`,
  which is (10,5,3,2) at low, **(16,5,3,2)** at quality 1 and (32,5,3,2) at high (x,y,z,w).
  `_TessellationLODRanges` is not set by any code I found, so it comes from the shader's Properties
  default, **(50, 100, 200, 300)**. The material does not save it.
- The same function also sets `_Water_CombinedLighting` (= ambient + primary), the SSR params, and
  the global keywords `_WATER_QUALITY_HIGH/MEDIUM`, `_WATER_REFLECTIONS` and `_OCEAN_MOTION_VECTORS`.
  It does not set `_TessellationLODRanges`, fog or cloud-shadow values.

## Formulas

All of these are set every frame by `WaterSystem.%6ca37953` (via `Shader.SetGlobal*`) unless
noted. `lin()` is Unity `Color.linear` (sRGB to linear on rgb; alpha unchanged).

| global | expression | source |
|---|---|---|
| `_Water_AmbientLighting` | `lin(A)`, A = TOD_Sky field +0x1fc | A.rgb = lerp(N, D, clamp01(sky+0xc4)); D = Day.AmbientColor.Evaluate(t).rgb x its alpha, N = Night.AmbientColor.Evaluate(t').rgb x its alpha; A.a = 1 (written in `TOD_Sky.%b9fe40f1`) |
| `_Water_PrimaryLighting` | `lin(L.color) * L.intensity` (all four components, so w = L.color.a x I) | L = TOD_Sky+0x220 (Components) -> +0x120 (LightSource) |
| `_Water_CombinedLighting` | `lin(A) + lin(L.color) * L.intensity` | (not in the Ocean PS b12 params; probably rivers/other water) |
| `_WaterSSR_FresnelCutoff` | `SSR.FresnelCutoff` = 0.02 | Rendering.ScreenSpaceReflections |
| `_WaterSSR_ThicknessParams` | `(ThicknessMin, ThicknessMax, ThicknessStartDist, 1/(ThicknessEndDist - ThicknessStartDist))` = (1, 20, 40, 1/60) | same |
| `_Water_ReflProbe` (texture) | ReflectionProbeEx (WaterSystem+0xb0) field +0x40 | only when the probe exists |
| `_Water_ReflProbe_HDR` | `(GammaToLinearSpace(1)=1, 1, 0, 0)` | constant |
| `_OceanWaterLevel` | WaterSystem static +0x210 (ocean level); -10000 when the check `FUN_1821458c0()` returns null | |
| `_TessellationLODMultipliers` | `Rendering.TessellationQuality[Q]`, Q = water.quality convar (clamped, also stored in WaterSystem.Quality +0x70) | scene: [ (10,5,3,2), (16,5,3,2), (32,5,3,2) ] |
| `_TessellationLODRanges` | not set by code; shader default (50,100,200,300) | census.txt:7499 (0 materials set it) |
| `_TropShore_*` | `_TropShore_Enabled` = 1 only when TropicalMaterial is set and the deep-sea/tropical test is true, then its colours (lin) / floats; otherwise 0 | |
| look (`_Water_OceanColor`, spec, smoothness, extinction, scatter, subsurface, foam, octaves, fallback normals, shore waves, refraction, distortion, `_LOD_scale`, `_OceanOctaveScale`, `_DeepOcean*Atten`, `_WaterClipOffset`/`_CLIP_OFFSET`, `_Water_FogMultiplier/_FogStrength`) | Beaufort-step blend of `OceanSpectrumSettings` materials (lin on the colours), as the dump already records | |

Probe config (`WaterSystem.%aeb463a4`, at OnEnable): a new hidden GameObject with
`AddComponent<ReflectionProbeEx>`, parented to the WaterSystem. Offsets are real; the header layout
is off by 4 bytes here. Values: refreshMode = 2 (via scripting); timeSlicing = SkyReflections.TimeSlicing (1);
resolution = 256; hdr = 1; shadowDistance = 0; clearFlags = 2 (solid colour); background =
(0,0,0,1); nearClip = 25; farClip = `%81326864` = TOD dome `localScale.x` (fallback 2500). The
pre-render callback `%740d1d58` sets the dome's localScale to 0.95 x the main camera's far clip and
its position to the camera's. It also sets the probe camera to clearFlags 2 with background (0,0,0,0).
Refresh (`%bb198080`): an accumulated timer re-arms the probe when it exceeds
`ProbeUpdateInterval` (1 s), and the probe re-reads farClip and timeSlicing at that point.

## Evidence (reproducible)

- Entry: `WaterSystem::Update` 0x185e3a680. It calls `%af429c08` 0x185e3e540 (wave simulation update)
  and `%504914dc` 0x185e4ffa0 (render update). The render update clamps the quality, then calls
  `%c8cfe008`, `%d555885a`, `%a8de7880`, `%bb198080` 0x185e4f4e0 (probe refresh), `%ac00d2fb`
  0x185e1f940 (keywords), **`%6ca37953` 0x185e52aa0 (all globals above)**, and per camera
  `WaterCamera.%1a379b76` 0x182126af0.
- Found via `ripref.py 0x1917091E8` + `bysite.py`: six WaterSystem methods hold the SetGlobalVector
  slot. The other four (`%ce439fd3` 0x185e220c0, `%9506aaf2` 0x185e30810, `%7af56791` 0x185e2c0f0,
  `%203a7245` 0x185e47130) read uninitialised ID-class offsets and nothing calls them. They are
  obfuscator decoys.
- Property IDs: static class `%72b54fd2+%cadbf049`, `.cctor` 0x1810b6450 (133 `PropertyToID`).
  Offsets: 0x244 Ambient, 0x3cc Primary, 0x38c Combined, 0x2b0 ReflProbe, 0xea8 ReflProbe_HDR,
  0x86c SSR_FresnelCutoff, 0x2dc SSR_ThicknessParams, 0xf70 TessellationLODMultipliers,
  0xa30 OceanWaterLevel. The decrypted table is in `out/il2cpp/26140533/trace/water/ids.tsv`; the
  annotated decompile is `trace/water/b_6ca3.c`.
- TOD: `TOD_Sky.%88c7a7f9` 0x180d2ae10 = Instance (the last entry of the static list).
  `%32b1c90d` 0x180ceac80 calls icall `Light::get_color_Injected` (string 0x18eded420) on
  sky+0x220 -> +0x120. `%db989034` 0x180cefbf0 calls `Light::get_intensity_Injected` (0x18eded500).
  The AmbientColor store at +0x1fc..0x208 is in `%b9fe40f1` 0x180d1c060 (called from `LateUpdate`
  0x180ce8550), through the `Gradient::Evaluate_Injected` icall on TOD_DayParameters+0x40 /
  TOD_NightParameters+0x48 (both are the `AmbientColor` gradient). The other TOD methods that write
  +0x1fc are decoys, and the setter `%757728b5` 0x180cf5190 has no direct callers.
- Gamma: the only `GammaToLinearSpace` use is the constant 1.0 in `_Water_ReflProbe_HDR`. The
  colours go through `Color.get_linear`, and the intensity is a plain multiply.
- Shader use (`out/client/water/dxbc/Nature_Water_Ocean/s0p0-ps-b12.asm`): Primary is cb0[35].xyz
  (foam `2.5 x v9.x + Primary` at :883, subsurface at :878, underwater at :923). Ambient is
  cb0[34].xyz / pi only in the back-face branch (:465) and the underwater-fog branch (:924). No
  `.w` is read. The HS (`s0p0-hs-b28.asm:108-204`) lerps the multipliers between the ranges by
  camera distance across 4 LODs.
- `_TessellationLODRanges`: no plain literal and no encrypted one. I tried 51 helper variants against
  194 keys (keys taken from the decompiles plus the `mov edx, imm` before every helper call). The
  closest property-ID classes are `WaterCamera+%488a0219` (`_Water_CausticsTex`), the `WaterCamera`
  ctor (`_BackgroundColorTexture`, `_PreFogCopy`, ...) and `WaterBody+%4291f09b`.
- Gotcha: `il2cpp-types.h` layouts are wrong for `TOD_Sky` (the code reads past the struct's end,
  +0x220) and for `ReflectionProbeEx` (off by 4 after +0xf9). Read offsets from the code, not from
  the header names.

## Differences vs our code (`tools/shader-oracle/src/refscene/ocean/globals.rs`)

- :36 `_Water_PrimaryLighting`: the formula is confirmed as long as `sun` = TOD light colour.linear x
  intensity x `--sun-scale`, which is what `refscene/globals.rs:50-53` feeds. Note that vanilla
  multiplies the intensity linearly. RRP's `rgb / GammaToLinear(w) * w` reproduces that only
  approximately with Unity's piecewise sRGB curve. w is unused, so leave it.
- :37-41 `_Water_AmbientLighting`: replace SH band 0 with `lin(TOD AmbientColor)` (no ambient
  multiplier, a = 1). It only affects back faces and underwater pixels, so the priority is low. If
  inputs.json lacks the TOD ambient, SH L0 / multiplier is the nearest proxy.
- :49 `_TessellationLODRanges`: use (50, 100, 200, 300), not 1e5..4e5. :50 `_TessellationLODMultipliers`:
  use (16, 5, 3, 2) at water.quality 1, not 1. Read both from data: `TessellationQuality` is on the
  `WaterSystem` that `crates/rsf-game/src/water/data.rs:156` already resolves (`Rendering`), and
  the range from the shader default. Doing this means tessellating the grid instead of "one level".
- Add `_Water_ReflProbe_HDR` = (1, 1, 0, 0), and `_Water_CombinedLighting` = ambient + primary for
  completeness.
- `ocean/mod.rs:111` `_Water_ReflProbe` = our sky view. This is right in kind: vanilla's probe sees
  the TOD dome, but through a dedicated 256 px HDR camera with near 25 and a black clear, so it also
  captures anything else in its culling mask beyond 25 m. Its mip chain/convolution is
  `ReflectionProbeEx`'s own (see Open questions), which may explain the evening "probe carries
  clouds and sun glow" gap (FIDELITY.md:644).
- No other fog, cloud-shadow or interaction globals come from WaterSystem. The zeroed
  `_HasVFog`/`_SceneFogMode`/cloud-shadow entries come from other systems, so they were not traced
  here.

## Open questions

- Gradient evaluation times for the TOD ambient: Ghidra drops the xmm1 argument (`fVar22`/`fVar19`
  in `%b9fe40f1`, likely sun- and moon-based), and the lerp factor sky+0xc4 is unnamed (probably
  TOD's day/night LerpValue).
- ReflectionProbeEx: the culling mask, how the cube's mips are filtered (`convolutionQuality`,
  `textureMipBias`), and which texture +0x40 holds. All are set in `ReflectionProbeEx` (0x1873d*
  to 0x18742*), which is heavily decoyed.
- Whether any per-camera code (WaterCamera, `WaterRendererFeature`) sets `_TessellationLODRanges` with
  a key outside the harvested set. A RenderDoc capture's HS cbuffer would settle this
  (cb0[130]/[124]).

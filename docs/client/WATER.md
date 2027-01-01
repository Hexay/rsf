# Ocean (rsf-game)

Code: `crates/rsf-game/src/water/` (data, waves, shore map, material, lighting, pass-dump entry),
`assets/shaders/rust_ocean*.wesl`. Reference: `tools/shader-oracle/src/refscene/ocean/`
(docs/client/FIDELITY-REFERENCE.md § Ocean in the reference).

## Data (client install)

- `WaterSystem` in the `BuildPlayer-Procedural Map` section names the ocean material (`Ocean`,
  `Nature/Water/Ocean`) and `ocean_settings` (octave scales 780/73/8 m, distance/depth
  attenuation, one `OceanSpectrumSettings` per Beaufort step whose `mainlandMaterial` holds the
  look: colour, spec colour, smoothness, foam). Clear weather = Beaufort 1, blended between the
  steps around it.
- Waves: `StreamingAssets/ocean_settings.physicsdata.dat` (octave 0, 72 baked frames). Octave 1 is
  the same field shrunk and sped up (vanilla runs an FFT: not ported).
- Shore vector map: built from the height map as TerrainTexturing does (`water/shore.rs` over `rsf_unity::distance_field`, the
  server's too); rivers and lakes count as land.

## Vanilla's ocean draw (water.quality 1, water.reflections 0)

From the `Nature/Water/Ocean` DXBC (`rsf-shader-dump --extract "Nature/Water/Ocean"`; the
displacement is in the domain shader):

1. WATER_DEPTH_NORMALS: per pixel, wave normal from `_Derivatives` (two octaves, near/far amounts
   by deep-water factor x camera-distance LOD) plus the two detail normal maps (scrolling with
   `_Time.x` = t / 20), into `_WaterSurfaceTexture` (normal, a = surface in front of the scene).
2. FORWARD: albedo = `_Water_OceanColor` x (1 - max spec); Disney diffuse x 0.307335 from the sun
   (`_LightColor0`) + the SH towards +y (domain shader); specular = `_Water_ReflProbe` along the
   reflection (y clamped to >= 0) at mip 6 pr (1.7 - 0.7 pr), x FresnelLerp(spec, saturate(smooth
   + reflectivity)) / (r² + 1). No sun highlight term: glare comes from the probe only. The water
   body (refraction, extinction, scattering, subsurface) is weighted by 1 - colour alpha, and the
   mainland alpha is 1, so it never shows. Foam (`_Turbulence` folds, shore waves, waterline)
   lit by 2.5 x the SH's red channel + `_Water_PrimaryLighting`. Then the shore fade blends to the
   refracted pre-fog background over the first metres of water.

rsf-game ports that front-face path in one forward draw (`rust_ocean.wesl`) with the RRP
lighting units: sun = pi x calibrated sun (RRP's `_LightColor`), ambient = SH band 0, the sky
reflection probe with Unity's 128 px mip numbering (`water/light.rs`). Differences kept: the
shore fade uses the height map (vanilla: the scene depth behind the surface), plain alpha
blending instead of the refracted background, no near clip (`_WaterClipOffset`).

## Cost

`animate_waves` rebuilds the two wave arrays on the CPU (rayon) straight into their images'
bytes, only when the wave clock moved: nothing in fidelity mode (paused clock). Measured
2026-10-25 (`cargo fid-test -- --ignored --nocapture wave_update_cost`): 0.48 ms per update
(3.1 ms on one thread); before, Tracy showed the system at ~1.6 ms per frame on the main thread
whether or not time moved. Moving the synthesis to a compute pass is the next step.

## Not ported

Rivers and lakes, underwater rendering (back faces are a flat dim colour), the water body
(only visible with colour alpha < 1), octave 1/2 FFT spectra, caustics, planar/SSR reflections
(water.reflections > 0), cloud shadows and fog on the water, tropical shore colours, interaction
ripples. Client globals, traced (docs/archive/il2cpp/water.md): `_Water_PrimaryLighting` = the TOD
light (sun or moon) colour.linear × intensity; `_Water_AmbientLighting` = TOD's linear ambient
colour; the reflection probe = WaterSystem's own 256 px HDR probe of the sky dome (black clear,
re-rendered every 1 s), `_Water_ReflProbe_HDR` (1, 1); `_TessellationLODRanges` is never set
(shader default 50/100/200/300), `_TessellationLODMultipliers` = WaterSystem's per-quality table
((10|16|32), 5, 3, 2 for water.quality 0|1|2).

# Fidelity harness: measured results

Part of docs/client/FIDELITY.md. Measurements behind the current state; each names its run so it
can be redone. Compare numbers only with numbers of the same harness version (offline renders
that ignored scene `weather` read ~0.7 EV darker).

## Known gaps

- Sky, sun, ambient, auto exposure, grading and the Hable tone curve follow vanilla's data
  (docs/client/SKY.md). Our auto exposure holds the camera's EV offset, so the `exposure`
  perturbation still shows in `exposure_ev`.
- Weather: VolumeClouds only behind rsf-game's non-default `clouds` feature (`sky::clouds`); no
  biome fog or rain; scenes pin clear weather.
- Offline mode (`--map`) has no network entities; use the live mode for real comparisons.
- The vanilla viewmodel is not drawn by rsf-game: keep hands empty or mask it.

## First real session (run1)

User settings `graphics.fov 90`, HUD on, 1366x768; ours `--fov 90` (1280x720, resampled),
compared with `--reference-fov 90`.

| Scene | Sent yaw | Vanilla compass | Result |
|---|---|---|---|
| beach_inland | 270 | ~115 | FAIL `view_match` (NCC 0.07): vanilla off pose |
| beach_sea | 90 | 90 | FAIL colour: ΔE 15.1/28.2, SSIM 0.60, scale 0.996 |
| hill_slope | 0 | ~245 | FAIL `view_match` (NCC 0.08): vanilla off pose |
| spawn_square | 180 | 180 | FAIL colour/structure: ΔE 14.0/31.0, SSIM 0.43, scale 1.002 |
| beach_evening | 270 | 270 | FAIL colour: ΔE 20.4/34.0, SSIM 0.57, scale 0.995 |

The real client honours ForceViewAnglesTo yaw and pitch (3 of 5 frames exact). The two off-pose
frames predate pose recording, so their cause (mouse input, or an RPC dropped around a long
teleport) is unknown; the director now re-asserts and records poses. run1 is still the vanilla
side of the offline comparisons below (`out/fidelity/final/vanilla`).

## Error attribution (offline tier-1, fov 90, vs run1)

`out/fidelity/attrib/final`; → ΔE = the class's contribution to the frame's mean ΔE. Water rows
predate the ocean port (FIDELITY-REFERENCE.md § Ocean in the reference).

| Scene (ΔE; − class offsets; − tile offsets) | Class | Area | → ΔE | ΔE | ΔL* | EV | Shade part |
|---|---|---|---|---|---|---|---|
| beach_sea (9.01; 6.60; 4.97) | water | 26 % | 2.36 | 9.0 | −7.1 | −0.31 | 56 % |
| | terrain | 17 % | 1.84 | 10.8 | −5.8 | −0.34 | 39 % |
| | sky | 32 % | 1.61 | 5.0 | +4.0 | +0.16 | 67 % |
| | grass | 12 % | 1.61 | 13.3 | −3.3 | −0.19 | 29 % |
| | terrain_blend | 10 % | 1.29 | 13.3 | −6.3 | −0.51 | 31 % |
| spawn_square (10.92; 7.92; 6.37) | prefab_foliage | 16 % | 3.13 | 19.4 | −13.2 | −0.96 | 46 % |
| | terrain_blend | 24 % | 2.62 | 11.1 | −7.7 | −0.53 | 36 % |
| | terrain | 27 % | 2.60 | 9.8 | −6.8 | −0.51 | 38 % |
| | sky | 24 % | 1.10 | 4.7 | +1.5 | +0.06 | 47 % |
| | prefab | 7 % | 0.94 | 12.9 | −1.0 | −0.11 | 46 % |
| beach_evening (10.88; 7.52; 5.21) | water | 27 % | 4.74 | 17.7 | −17.7 | −0.83 | 68 % |
| | sky | 40 % | 2.11 | 5.3 | −0.5 | −0.01 | 69 % |
| | grass | 16 % | 2.05 | 13.2 | −1.8 | −0.09 | 22 % |
| | terrain | 11 % | 1.20 | 11.1 | −2.4 | −0.16 | 30 % |

Read with the frames: land is uniformly darker on spawn_square (−0.5 to −1 EV in `.dl.png`)
while every G-buffer term and the light accumulation match the reference there: an input (sun /
ambient level, exposure), not maths; vanilla's tall grass is also redder (Δa* −8). Sky is content:
clouds and the server-spawned trees offline frames lack. Grass and flowers are content (22–42 %
shade; placement seeds are runtime values, the heather patch on spawn_square is absent).

## RRP deferred path vs the reference

Tier-1 dumps, fov 75, no shadows, terrain forward on ours and none in the reference; shared
surfaces = eye depths within 3 %:

| | spawn_square | hill_slope |
|---|---|---|
| G-buffer diffuse, standard: ours/ref mean (median) | 1.00 (1.00) | 1.00 (1.00) |
| F0 / occlusion / smoothness SSIM | 1.000 / 0.999 / 0.946 | 0.999 / 0.998 / 0.998 |
| normal angle, standard: median / p95 | 5.1° / 21.7° | 0.3° / 2.5° |
| light accumulation, standard | 0.96 (0.99) | 1.00 (1.00) |
| light_accumulation pass SSIM | 0.827 | 0.996 |

- Tolerance: G-buffer terms within 1 % of the reference (the oracle's per-material exactness
  thresholds), light accumulation within 5 % on standard surfaces.
- spawn_square's standard normals (median 5°) are texture filtering on the grazing ground:
  `smp` samples every map with the albedo's sampler, the reference each texture with its own
  (anisotropy); the oracle's face-on quad is exact. 289 hill_slope foliage pixels (distant plants)
  have normals ~50° off: unexplained.
- Frame time (tier1, 1280x720, interleaved runs): RRP within ±3 % of the bevy_pbr path.
- Oracle sweeps after the Blend 4-Way detail fix (`_DetailApplyBeforeBlendLayers` 0 = detail after
  the layers without its normal; weight `_DetailLayer_Blend*`; mask on the detail UV under
  `_DetailMask_ST`): 4-Way 9/10 exact, Blend Layer 14/16, Standard 27/30.

## RRP shadows

Vs `shader-oracle reference`'s shadow (from the dump's `sun_shadow` cascades and `casts_shadows`
draws), sun visibility on surfaces both sides draw at the same depth, `-- --terrain-forward` vs
`--no-sun-shadows --terrain-forward`: spawn_square mean 0.9924 ours / 0.9928 reference, mean
|Δ| 0.0012, shadowed-pixel IoU 0.74; hill_slope 0.9974 / 0.9984, |Δ| 0.0011, IoU 0.57. Covers
prefab-on-prefab shadows only (that reference had no terrain or Terrain Blend rocks). Caster bias
removed the thin lit lines where rocks meet the ground; no acne on hill_slope's slopes.

Cost (`rsf-game --gpu-timings`, spawn_square / hill_slope, fov 90, RTX 4070 Ti S): sampling
(`rrp_deferred_lighting`) ~0.1–0.2 ms; casters (`per_view_shadow_pass`) 0.6–1.3 ms; GPU
preprocessing (`uniform_allocation` + `bin_unpacking`) 1.4–3.5 ms. The GPU total is ~4–5 ms of an
8–16 ms frame: the frame is CPU-bound, and a `bevy/trace_chrome` build shows the shadow cost in
bevy's render world per view x instance (instance buffers, preprocess bind groups, command
submission). Sampling tricks (half-res, early-outs) have ≤ 0.2 ms to win.

## Real-capture comparison

Run `out/fidelity/vanilla-20261025-1414` (client 26140533, 5 tier-1 scenes, RRP):
`shader-oracle runtime` values vs our `inputs.json` (`rsf.light_final` = `_LightColor0` in the
capture's form). Fixed from the capture:

| Input | Vanilla | Fix |
|---|---|---|
| `TOD_Fogginess` (`weather.fog 0`) | 0.25 | per-biome floor (`sky/climate.rs`, docs/client/SKY.md) |
| Sun `_LightColor0` | (51.5, 47.7, 44.5, w 6) | intensity 8 x (1 - fogginess); `SUN_SCALE` removed |
| `TOD_SunSkyColor`, `GroundColor`, `MoonSky`, `MoonHalo`, `SunMeshColor`, `FogColor` | raw gamma (0.75, 0.839, 1) | raw (`sky::state`) |
| `TOD_SunMeshBrightness` | 300 | follows fogginess |
| Grading (`_WhiteBalance`, contrast, saturation, Hable segments, `_InvGamma`, `_Lift`) | tundra profile (spawn, hill), tundra/arctic blend (beach) | biome volumes weighted 1 - (1 - w)^2 at the camera, in biome order (`lighting::biome_post`); RRP's ToneMapping defaults (`grade.rs`); all 5 digits |
| Reflection probe | 64x64 RGBA16F cube | `envmap::VANILLA_PROBE_FACE` 64 |
| Foliage `_Translucency` | raw (HDR prop) | raw |
| EnvSync clock | pinned per sync | reset per message |

Matching already: ambient SH (L0 only, `ambient_SHA*.w`), exposure (1.68179 = 2^0.75 at the
-0.75 EV clamp on 4 scenes), TOD scattering constants, ocean globals (`_Water_OceanColor` 3 %
off), `global_SkyReflection_HDR` (1, 1), camera planes (0.05 / 1222). `PostProcessSubsurface`
is not modelled (pixel-identical on the compared surfaces).

## Capture replay results

What the director runs got wrong (input noise, gone with replay): eye position, not angles —
vanilla's player stood 6 cm higher on the beach and 11 cm higher / 12 cm north on hill_slope
(server snap); sun 0.3–0.4° late (our clock advanced between syncs); beach fogginess 0.235 / sun
intensity 6.12. Offline director pose → replay (same binary; SSIM, EV, ΔE mean):

| pass | beach_inland | beach_sea | hill_slope | spawn_square | beach_evening |
|---|---|---|---|---|---|
| gbuffer_diffuse | 0.81→0.90, ΔE 3.1→1.9 | 0.70→0.80, ΔE 3.6→2.5 | 0.63→0.62, ΔE 6.0→5.4 | 0.71→0.69 | 0.81→0.90, ΔE 3.1→1.9 |
| gbuffer_normal (mean angle) | 0.66→0.77 (17.7→11.9°) | 0.60→0.71 (15.2→13.0°) | 0.66→0.74 (16.1→11.7°) | 0.76→0.74 | 0.65→0.77 |
| gbuffer_smoothness | 0.62→0.70 | 0.56→0.61 | 0.44→0.62 | 0.85→0.86 | 0.62→0.70 |
| light_accumulation | 0.60→0.65, +0.17→+0.43 EV | 0.52→0.56, +0.09→+0.32 | 0.55→0.56, +0.16→+0.23 | 0.65→0.62, +0.07 | 0.47→0.48, +0.25→+0.43 |
| sky | 0.96, −0.16→−0.13 | 0.98, −0.04→−0.05 | 0.97, −0.08 | 0.98, −0.15 | 0.95, −0.14 |
| opaque_hdr | 0.54→0.59 | 0.58→0.59 | 0.42→0.51 | 0.49→0.47 | 0.54→0.53, −0.39 |
| water | 0.65→0.71 | 0.71→0.72 | 0.29→0.26 | — | 0.59, −0.57→−0.56 |
| pre_post_hdr | 0.69→0.72 | 0.69→0.70 | 0.62→0.67 | 0.54→0.52, +0.15 | 0.69, −0.21 |
| post_output | 0.61→0.65, ΔE 6.1→5.6 | 0.58→0.59 | 0.52→0.59, ΔE 9.8→8.9 | 0.48→0.46 | 0.58→0.59 |

The exact camera doubles the shared-surface mask on the beach and hill (14→31 %, 20→45 %,
20→41 %), so the light_accumulation EV "regression" is the mask, not the inputs: on the newly
shared lit sand/rock ours/vanilla light is 1.33–1.53 (G-buffer diffuse 1.03). What remains with
identical inputs is ours: (1) lit ground 1.2–1.5x too bright in light accumulation (cloud shadows
are absent here, but also check the sun/shadow terms on sand); (2) sky −0.05..−0.16 EV with
identical TOD constants (VolumeClouds' far-field atmosphere dims/fills the whole sky);
(3) water/probe (no clouds or sun glow in our probe: beach_evening −0.57 EV); (4) G-buffer
normal/smoothness/occlusion SSIM 0.6–0.85 = placement (grass seeds, missing entities) and texture
filtering. spawn_square barely moves: its camera already matched to the millimetre.

## Iteration loop timings

spawn_square, tier1 (Ryzen 7800X3D, RTX 4070 Ti S, near-cold OS file cache):

| Step | Time |
|---|---|
| shader edit → binaries | 0 (`--watch`; change check 0.2 s) |
| Rust edit in rsf-game → binaries | 4.7–5.0 s (rust-lld 1.2 s; link.exe was 2.6 s) |
| rsf-game `--dump-passes`, one scene | 8.2–8.8 s one-shot; watch re-render 2.4 s (1.5 s settle) |
| `shader-oracle reference` | 3.8–4.3 s; 0.2–0.5 s when cached |
| `fidelity passes` (PBR / RRP dump) | 1.8–2.2 / 3.7 s |
| `shader-oracle sweep --sample 10` | 3.1 s |
| shader iteration end to end | 5.2–5.5 s (PBR), one command |

`fidelity passes` is dominated by NCC alignment search: rayon-parallel with an integer-shift fast
path and row-hoisted bilinear sampling (`align.rs`), three passes at a time (0.4 GB peak; all
twelve at once: 2.9 s but 1.4 GB). The reference LZ4-decompresses each shader's D3D11 blob once
per shader and decodes textures in parallel batches. rsf-game's one-shot: install open 1.4 s,
first frame 2.2–2.7 s, everything loaded at its start size 4.1–4.8 s, streaming settled
5.7–6.3 s, then the scene's 5 s `settle_ms` (counted from placement) and the dump. Vulkan
pipelines compile within loading; on DX12 FXC added ~19 s (DXC: none). Defender: FIDELITY.md
§ Iteration loop.

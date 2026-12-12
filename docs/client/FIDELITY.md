# Rendering fidelity harness — vanilla client vs rsf-game

Measures how close `crates/rsf-game` looks to the real Rust client, scene by scene. Both clients
are put at identical viewpoints (position, view angles, FOV, resolution, time of day, weather,
render settings); frames are compared with colour, structure and geometry metrics; a scene fails
when it misses its thresholds.

| Piece | Where |
|---|---|
| Scene files, presets, allow-list | `data/fidelity/tier1.toml`, `data/fidelity/presets.toml`, `data/fidelity-allow.toml` |
| Scene director (server) | `crates/rsf-server/src/director/` behind `+rsf.director <scenes.toml>` (nothing runs without it) |
| Our frames | `rsf-game --fidelity <scenes.toml>` (`crates/rsf-game/src/fidelity_mode/`) |
| Vanilla frames, compare, settings | `tools/fidelity` (`task fidelity -- <cmd>`) |
| Self-test | `tools/fidelity/selftest.ps1` (Windows; `data/fidelity/selftest.toml`) |
| RenderDoc capture/export, per-pass diff, captured draws | `tools/fidelity/rdc/`, `fidelity rdc`/`passes`, `data/fidelity/passes.toml`, `rsf-game --dump-passes`, `shader-oracle replay` |
| Vanilla reference frames (offline, client DXBC) | `shader-oracle reference` (FIDELITY-REFERENCE.md § Vanilla reference renderer) |
| Per-class error attribution | `fidelity attrib` (FIDELITY-REFERENCE.md § Error attribution) |
| Offline shader bytecode | `rsf-shader-dump` (`crates/rsf-assets/src/bin/rsf-shader-dump/`) |

Everything a run writes goes under `out/fidelity/` (gitignored). Frames, captures and shader
dumps contain Facepunch's content: never commit them.

Parts:
- docs/client/FIDELITY-SESSION.md — server-settable client settings, the live capture session's user steps, frame sidecars and FOV.
- docs/client/FIDELITY-RENDERDOC.md — § RenderDoc path (`rdc` tools, self-capture validation), the real
  client under RenderDoc, `vanilla-session.sh` steps and SUMMARY.md.
- docs/client/FIDELITY-REFERENCE.md — § Vanilla reference renderer, § Colour uploads, § Error attribution;
  terrain, post, Terrain Blend and ocean in the reference.
- docs/client/FIDELITY-RRP.md — § RRP deferred path, § RRP shadows (rsf-game's lighting).
- docs/client/FIDELITY-RESULTS.md — known gaps and measured results (run1, attribution, RRP/shadows vs reference, real capture, replay, loop timings).
- Graphics state by name (not pixels): docs/client/STATE-DUMP.md.

## Tiers

| Tier | Real client | rsf-game | Status |
|---|---|---|---|
| 1 | post-processing off (AO, bloom, lens dirt, motion blur, shafts, sharpen, vignette, DoF, AA 0, DLSS/DLAA off, render scale 1) | MSAA off, no post | built, self-tested |
| 2 | post on (AO, bloom, shafts, sharpen, vignette; AA still 0) | `post = true`: warned and ignored until rsf-game has a post stack | session ready (`tier2.toml`, `vanilla-session.sh --tiers tier1,tier2`, post entries in `passes.toml`); no capture yet (2026-11-21) |
| 3 | the user's own `client.cfg` unchanged | MSAA 4 | config only (`presets.toml [tier3]`) |

`tier2.toml` = `tier1.toml`'s scenes with `preset = "tier2"` (keep the scene lists in sync), so
tier 1 vs tier 2 captures differ only by post. Tier 3 also needs the per-quality convars that
`fidelity settings` lists as UNMAPPED.

## Scene files

`data/fidelity/tier1.toml` (checked by `task fidelity -- check <file>`):

- `[run]`: `map`, `preset` (key into `presets.toml`), `fov` (vertical, one per run: not
  server-settable), `width`, `height`, `signal_file`, `start_delay_ms`, `hold_ms`.
- `[defaults]`: `time` (hours), `date` ([y, m, d], sun declination), `settle_ms`,
  `engine_time` (seconds, default 120: the director pins EnvSync's `engineTime` to it and re-sends
  every second through settle and hold; the clouds' wind-scroll clock, scroll = wind × clock;
  offline renders use it frozen), `weather` (`weather.<key>` overrides; pin every chance to 0 and
  `clear_chance` to 1 so nothing random starts), `masks`, `[defaults.pass]` thresholds.
- `[[scene]]`: `name`, `pos` ([x, z] stands on the terrain via the server's height map; [x, y, z]
  exact feet position), `yaw` (Unity: 0 = +z north, 90 = +x), `pitch` (positive looks down), and
  any default overridden per scene. `masks` are `[x, y, w, h]` fractions of the frame, excluded
  from every metric. `tier1.toml` masks the vanilla HUD (crosshair, compass strip, vitals,
  hotbar, debug text), measured at 1366x768; fractions scale with resolution at 16:9 (Unity's UI
  scales with the frame there), so other aspect ratios need their own masks.

Signal file: JSON lines `{"seq", "event": start|scene|capture|done, "scene", "t_ms", "run",
"hold_ms"}`; the director truncates it at startup; readers tail it from its current end.

## Metrics and how to read them

Ours is resampled to the reference's size; masked pixels are copied from the reference.

| Metric | Definition | Fails when | Reads as |
|---|---|---|---|
| `de_mean`, `de_p95` | CIEDE2000 per pixel, sRGB -> linear -> XYZ (D65) -> Lab; mean and 95th percentile | above limit | colour/material; ΔE heatmap (white = 30+) |
| `ssim` | SSIM on Rec.709 luma (11-tap Gaussian, sigma 1.5); `ssim_ms` = weighted SSIM over 3 dyadic scales (reported only) | below limit | structure/texture; `1 − SSIM` heatmap |
| `edge_f1` | Sobel edges, strongest 8 % per frame, matched within 1 px; F1 of precision/recall | below limit | geometry missing/extra/misplaced; overlay (red ref, green ours, yellow both) |
| `shift_px` | global similarity warp on gradient magnitude, coarse-to-fine NCC search, sub-pixel fit: `ours(c + s·(p − c) + d) ≈ ref(p)` | `|d|` above limit | view direction; converted to `yaw_err_deg`/`pitch_err_deg` |
| `scale_err` | `|s − 1|` of that warp | above limit | FOV; converted to `fov_ours_deg` |
| `parallax_px` | residual shift of each of 4x3 textured tiles after the global warp, largest | above limit | camera position (near and far content disagree) |
| `exposure_ev` | log2 of mean linear luminance ratio, ours / reference | `|ev|` above limit | brightness; after tonemapping ×1.2 exposure shows as ×1.08–1.12 |

Two checks stop compare from reporting geometry numbers on frames that show different views
(status FAIL, every number replaced by "views differ"):
- `pose`: the sidecars' poses (each side's own, or the single server pose) differ from the scene
  or from each other by more than 3° or 1.5 m.
- `view_match`: gradient NCC at the best warp below 0.2 (`MIN_ALIGN_NCC`), the coarse-search peak
  less than 0.15 above its search window's mean, or the best scale/shift at the search bounds.
  Calibration (run1): different views NCC 0.07–0.08, margin 0.04–0.09; matching views NCC
  0.35–0.46, margin 0.22–0.35.

`likely:` lines name geometry causes first (FOV, view direction, position), then exposure, then
colour/material or structure. Fix geometry first: a misaligned frame makes every per-pixel metric
meaningless. Allow-list `data/fidelity-allow.toml`: `[[allow]] scene = "<name>|*", metric =
"<metric>", reason = "<one line>"`; a failing metric with an entry makes the scene ALLOWED (exit
0); unused entries are reported.

## Self-test

`pwsh tools/fidelity/selftest.ps1` (Windows): rsf-game renders `selftest.toml` offline twice (base, base2), then once
per perturbation (`rsf-game --perturb`); each is compared with base under strict thresholds. A row
passes when its metric catches it and no forbidden kind fires:

| Perturbation | Must be caught by |
|---|---|
| none (base2) | nothing: pixel-identical (ΔE 0.00, SSIM 1.000) |
| FOV +2° | `scale_err` (no exposure); expect scale ~0.965 |
| camera +0.5 m right | `parallax_px`, `shift_px` |
| exposure ×1.2 | `exposure_ev` (no geometry) |
| `grey=rock` material | `de_mean`, `de_p95` (no geometry) |

Determinism: fidelity mode pauses `Time<Virtual>` at 0 (`pin_animation_clock`; bevy's shader
`globals.time` follows it: waves, grass wind); pacing, settle and auto exposure stay on
`Time<Real>`. Offline scenes apply their `weather` overrides (`SceneWeather`) as the live
director's replicated convars do. `selftest.ps1 -Iter -Target <dir>` uses `cargo fid` binaries.

## Per-pass diff

`fidelity passes <rdc-export> <rsf-game-shot-dir> --scene <name> [--map data/fidelity/passes.toml]`
compares each mapped pass: per-channel mean/bias/ratio/abs/p95/RMSE/correlation, the frame
metrics (SSIM, edge F1, alignment; exposure and ΔE for colour) on a display transform shared by
both sides (HDR: Reinhard at 0.18 / vanilla's mean luminance), normal angle for G-buffer normals
(`fidelity::gbuffer`, shared with the oracle), relative eye-depth error and sky agreement for
depth. Masks `sky`/`geometry` come from both sides' depth (vanilla: far plane; ours: the dome
distance in `inputs.json`). Writes `report.md`, `report.json`, per-pass `-ref/-ours/-ssim.png`.
Ours: `rsf-game --fidelity … --dump-passes` → `<shot-dir>/passes/<scene>/*.exr` + `inputs.json`.

| Vanilla pass (RRP, D3D11) | Target | rsf-game |
|---|---|---|
| GBuffer RT0 / RT1 (R8G8B8A8_SRGB) | diffuse, occlusion / F0, smoothness | `gbuffer0/1.exr` |
| GBuffer RT2 (A2B10G10R10) | 12-bit octahedral normal, material tag | `gbuffer2.exr` |
| GBuffer RT3 = colour attachment | indirect diffuse + emission | `gbuffer3.exr` (emission only, as vanilla with deferred indirect on) |
| GBuffer depth (D32, reversed-Z) | depth | `depth.exr` (reversed-Z, infinite far) |
| Deferred Lighting / Deferred+ Lighting | light accumulation | `light_accum.exr` |
| Skybox | sky over the cleared accumulation | `hdr_prepost.exr`, sky mask |
| Opaque Geometry | opaque HDR | `hdr_prepost.exr`, geometry mask (ours includes water/transparent) |
| Transparent / Refractive Geometry | pre-post HDR | `hdr_prepost.exr` |
| Amplify Occlusion Occlusion/Blur, Apply (tier 2) | SSAO buffer, lit colour | gap: vanilla pass/eid reported |
| BRP_Bloom p0-1 prefilter, p2-3 downsample, p4-5 upsample (tier 2) | bloom levels (`vanilla_any_size`) | gap |
| Post FX Stack p17 OverlayUber; SharpenAndVignette p0-2 (tier 2) | pre-sharpen image; sharpened/vignetted | gap |
| Post FX … Back Buffer Blit, present | post output | the scene PNG |

The real client's release build emits **no debug markers**: `passes.toml` matches real-capture
passes by the shaders `shader-oracle runtime` identified in them (`<run>/runtime.json`, prefix
match on "<shader> p<pass>"), plus `vanilla_before` / `vanilla_resource_of` bounds (the HDR target
= G-buffer RT3); the reference's labels stay in the same lists. `fidelity passes` flips D3D11
camera targets (Unity renders them Y-flipped), recovers R16G16B16A16 half floats and SRGB G-buffer
views from exports that saved TYPELESS targets as UNORM (`passes/export.rs load_target`; newer
exports cast to the bound view and record `view_format`). `[depth] vanilla_near/far` = the
capture's `_ProjectionParams` (0.05 / 1222 on client 26140533). RRP's Skybox pass never runs for
the main camera (TOD forces `clearFlags` Color): the visible sky is the TOD Scattering blit, which
the reference exports under a label containing "Skybox".

## Capture replay

`rsf-game --map <map> --replay-capture <run>[/<scene>] --dump-passes --shot-dir <dir>` (offline,
no server; scene file = `<run>/scenes.toml` unless `--fidelity`, one scene for `<run>/<scene>`)
renders each scene from the vanilla capture's `<run>/runtime.json` instead of the director pose
and our clock/adaptation (`fidelity_mode/capture_replay/`). `vanilla-session.sh --skip-vanilla
--replay [--target <dir>] --run <run>` re-runs runtime → replay → passes into `<run>/ours-replay`
and `export/<scene>/passdiff-replay` (`passes-replay-<scene>.log`).

Replayed, per scene (each value = the most common one over the scene's identified draws):
- Camera: `unity_MatrixV` whose inverse sits at `_WorldSpaceCameraPos` (Bevy transform = mirror x
  V⁻¹), FOV from the first `unity_MatrixVP`/`_ViewProjMatrix` that is V times a perspective
  matrix, near `_ProjectionParams.y`, window = `_ScreenParams`. Needs runtime.json with
  `registers` (every register of matrices/arrays; registers = columns): regenerate older ones.
  Far stays ours (8000): the sky dome sits at the far plane; vanilla culls at 1222 m.
- Sky frame (`sky::evaluate_sky` hook): sun/light/moon directions (TOD_* or, where a scene's draws
  lack them, TOD_Local*/`_WorldSpaceLightPos0`), `_LightColor0` → light colour + intensity,
  `ambient_SHA*.w` → flat ambient, every TOD scattering input and `_TOD_LerpValue`.
- Post: `_AutoExposureTex` as a fixed exposure, the grading globals (`_ColorAdjustments`,
  `_WhiteBalance`, `_Lift`/`_InvGamma`/`_Gain`, Hable segments).
- Animation time: `Time<Virtual>` = `_Time.y`, still paused (vanilla's wave clock being `_Time.y`
  is assumed).

Not replayed: clouds, ocean look (`_Water_*`), terrain splat colours, wind zone params; offline has
no network entities. Results: FIDELITY-RESULTS.md § Capture replay results.

## Captured draws

`shader-oracle replay --draw <export>/draws/<eid> [--material <name>] [--ours-inputs
<shot-dir>/passes/<scene>/inputs.json]` (D3D11 captures):

1. **Floor**: the captured DXBC replayed on D3D11 with every captured input and each target
   initialised to its pre-draw bytes, vs the captured post-draw target. Bit-exact on the same
   adapter; WARP vs NVIDIA differs by BC decode (RT0 max 3e-2).
2. **Inputs**: the variant is identified by byte-exact bytecode match against the install
   (identical programs are shared between shaders, e.g. Rust/Standard and Rust/Standard + Wind:
   pass `--material`/`--shader` to pick); its parameter layout names every captured constant,
   listed beside the oracle's reconstruction (`values::fill`) and rsf-game's `inputs.json` (sun
   `_WorldSpaceLightPos0`/`_LightColor0`, flat ambient as `ambient_SHA*.w`, `TOD_*` sky and fog,
   camera, exposure, clock under `rsf.*`).
3. **Maths** (`--material`): the material's constants replaced by the captured values (Color
   properties de-linearised), then `run::run_material` diffs vanilla's DXBC against our WGSL per
   G-buffer term; each bound texture is checked for byte identity with what the oracle loads.

An rsf-game self-capture's draw dumps carry Bevy's view/lights/material uniforms by name.

## Draw matching

`fidelity drawmatch <export>/<scene> <ours-dump> [--runtime <runtime.json>] [--out <dir>]` pairs
every vanilla draw of a capture with rsf-game's equivalent and ranks the divergences (biggest
geometry first): missing objects, extra objects, wrong LOD, wrong shader/constants. No client
needed. Writes `report.md` + `report.json`.

- **Vanilla side**: `runtime.json` (found walking up from the export scene dir), `actions.json`
  (index counts), `consts/index.json` (per-program use counts); world position = translation of
  `unity_ObjectToWorld` (row-major; column 3 of rows 0–2).
- **Our side**: `drawlist.json` resolved by `shader-oracle oursinfo --drawlist <dump>/drawlist.json`
  into `ours-info.json` (shader, submesh index count, Color props, texture slots) so both sides key
  by shader + geometry; run `oursinfo` first, else ours are only kind/material-id grouped.
- **object** mode (an `allconsts` export): pair by nearest world position (`POS_TOL` 0.6 m);
  unmatched vanilla = missing, unmatched ours = extra, paired = LOD (index ratio) + shader/constant diffs.
- **family** mode (default deduped export): per-shader-family draw/index totals (ranked,
  `⟵ MISSING`/`EXTRA`, idx ratio = LOD/population proxy) plus vanilla-only pipeline/post/effect
  passes; terrain and ocean annotated (ours draws them outside `drawlist`).

`fidelity rdc export --draws allconsts[:N]` dumps **every** drawcall as `consts/<eid>/`, sharing a
content-addressed `consts/pool/`: identical bytecode and constant buffers are written once and
referenced by `../pool/<hash>`; only per-object cbuffers cost per draw. `.rdc` files are deleted
after export, so `allconsts` must be requested on the capturing run (`vanilla-session.sh` export
line); it cannot be re-derived from a deduped export.

## Offline shader bytecode (no game process)

The bundles carry the D3D11 programs. `rsf-shader-dump` (rsf-assets) reads them from the client
install (read-only) and writes to `out/` only:

```
cargo run -p rsf-assets --release --bin rsf-shader-dump -- --list "blend layer"
cargo run -p rsf-assets --release --bin rsf-shader-dump -- --extract "Rust/Standard Blend Layer" ^
  --pass 0 --keywords _BASELAYER_ON,DIRECTIONAL --out out/fidelity/dxbc
```

Per variant (keywords must all be present; up to 64 per pass and stage): `<stem>.dxbc`,
`<stem>.txt` (keywords, I/O signatures, chunks), `<stem>.asm` (Windows SDK `fxc /dumpbin`, found
under `Windows Kits\10\bin`), plus `s<sub>p<pass>-<vs|hs|ds|ps>-params.txt` (hull/domain stages for
tessellated shaders such as the ocean): Unity's constant-buffer layout (`cb0[n]` -> property name).
Unity strips DXBC reflection (no RDEF), so that table is the only name source; variant-specific
parameters (`m_ParameterBlobIndices`) are not decoded. Example: the Blend Layer forward PS reads
`cb0[257].x/.y/.z` = `_DetailBlendFactor`, `_DetailBlendFalloff`, `_DetailBlendMaskMapInvert`.

## Iteration loop

```
tools/fidelity/loop.sh            # cargo fid -> rsf-game one-shot dump -> reference (cached) -> passes
tools/fidelity/loop.sh --watch    # same, with one persistent rsf-game: shader edits need no build
tools/fidelity/loop.sh --stop     # end the watcher
  [--scene spawn_square] [--out out/fidelity/loop] [--target target-rdc] [--sun-scale 3.14159]
  [-- extra rsf-game args, e.g. --no-world --no-grass (terrain only) or --lighting pbr]
```

Prints per-step ms, ours/reference luminance per G-buffer class and one line per compared pass
(`<out>/reference/<scene>/passdiff/report.md`). Timings: FIDELITY-RESULTS.md § Iteration loop timings.

- `--watch` runs a copy (`<out>/rsf-game-watch.exe`, so `cargo fid` can relink) whose
  `shader_reload` re-reads `crates/rsf-game/assets/shaders/*`; re-render via `<shot-dir>/rerun`,
  done = `watch.txt`. No `.rs`/`Cargo.toml` newer than the binary: no build. A rebuilt binary or
  other arguments restart the watcher.
- The reference re-renders only when the hash of `drawlist.json`, `inputs.json`, `sky_cube.exr` or
  the oracle binary changes, so its ratio lines are stale after a shader edit.
- `cargo fid` links with rust-lld (a target dir built with another linker rebuilds once, ~9 min at
  -j4); more jobs do not speed an incremental rebuild. `cargo fid-clippy` / `fid-test` keep the linker.
- Memory: rsf-game and the reference each peak ~1.9 GB commit; below ~4 GB free commit builds and
  the reference fail (`memory allocation ... failed`, E0463): `--stop` the watcher.
- Defender: ~1 CPU-s per incremental build, +0.4 s on a fresh exe's first launch; excluding the repo,
  target dirs, `.cargo`/`.rustup` and the build tools saves ~0.5 s per Rust iteration.

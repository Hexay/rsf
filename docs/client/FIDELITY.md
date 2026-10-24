# Rendering fidelity harness — vanilla client vs rsf-game

Measures how close `crates/rsf-game` looks to the real Rust client, scene by scene, so rendering
work is driven by numbers. Both clients are put at identical viewpoints (position, view angles,
FOV, resolution, time of day, weather, render settings); frames are captured and compared with
colour, structure and geometry metrics; a scene fails when it misses its thresholds.

| Piece | Where |
|---|---|
| Scene files, presets, allow-list | `data/fidelity/tier1.toml`, `data/fidelity/presets.toml`, `data/fidelity-allow.toml` |
| Scene director (server) | `crates/rsf-server/src/director/` behind `+rsf.director <scenes.toml>` (nothing runs without it) |
| Our frames | `rsf-game --fidelity <scenes.toml>` (`crates/rsf-game/src/fidelity_mode/`) |
| Vanilla frames, compare, settings | `tools/fidelity` (`task fidelity -- <cmd>`) |
| Self-test | `task fidelity:selftest` (`tools/fidelity/selftest.ps1`, `data/fidelity/selftest.toml`) |
| RenderDoc capture/export, per-pass diff, captured draws | `tools/fidelity/rdc/`, `fidelity rdc`/`passes`, `data/fidelity/passes.toml`, `rsf-game --dump-passes`, `shader-oracle replay` |
| Vanilla reference frames (offline, client DXBC) | `shader-oracle reference` on a pass dump's `drawlist.json` (§ Vanilla reference renderer) |
| Per-class error attribution | `fidelity attrib` (§ Error attribution) |
| Offline shader bytecode | `rsf-shader-dump` (`crates/rsf-assets/src/bin/rsf-shader-dump/`) |

Everything a run writes goes under `out/fidelity/` (gitignored). Frames, captures and shader
dumps contain Facepunch's content: never commit them.

## Tiers

| Tier | Real client | rsf-game | Status |
|---|---|---|---|
| 1 | post-processing off (AO, bloom, lens dirt, motion blur, shafts, sharpen, vignette, DoF, AA 0, DLSS/DLAA off, render scale 1) | MSAA off, Bevy tonemapping, no post | built, self-tested |
| 2 | post on (AO, bloom, shafts, sharpen, vignette; AA still 0) | `post = true`: warned and ignored until rsf-game has a post stack | config only (`presets.toml [tier2]`) |
| 3 | the user's own `client.cfg` unchanged | MSAA 4 | config only (`presets.toml [tier3]`) |

To run tier 2 or 3: copy `tier1.toml` with `preset = "tier2"` (or pass `--tier tier2` to
`fidelity settings`), loosen `[defaults.pass]`, and repeat the session below. Tier 2 becomes
meaningful once rsf-game renders bloom/AO; tier 3 also needs the per-quality convars that are
UNMAPPED today (see `fidelity settings`).

## What the server can set on the client, and what is manual

The client is IL2CPP, so its own console allow-list is not visible. The server decompile shows
the gate (`Facepunch.Console/ConsoleSystem.cs`, server-sent clientside commands are blocked unless
`AllowRunFromServer`), and no `graphics.*` or `effects.*` convar carries that flag.

| Setting | How | Server-settable |
|---|---|---|
| Position | `BasePlayer.Teleport` = MovePosition + ClientRPC `ForcePositionTo(Vector3)` | yes (director) |
| View direction | ClientRPC `ForceViewAnglesTo(Vector3 forward)`: a world forward vector, not Euler angles | yes, yaw and pitch (run1); the director re-asserts it when a client's ticks disagree |
| Time of day | EnvSync (`net_env.prefab`) snapshot `environment.dateTime` (`DateTime.ToBinary`); re-sent every 1 s during a scene, because clients run their own day clock between syncs | yes, needs `+rsf.save` (EnvSync only exists as a restored entity) |
| Weather | `weather.*` replicated convars broadcast as `ConsoleReplicatedVars` (as `ServerMgr.OnReplicatedVarChanged` does) | yes |
| FOV, AA, post effects, HUD, quality | client convars, no `AllowRunFromServer` | **no**: manual checklist |
| Window size / mode | options menu | **no**: manual |

`fidelity settings` reads the client's `cfg/client.cfg` (read-only; default
`C:\Program Files (x86)\Steam\steamapps\common\Rust\cfg\client.cfg`) and writes the checklist.
`graphics.hud` is not a saved convar, so it is always listed. With the user's cfg on 2026-10-19 the
tier-1 lines were `effects.antialiasing 0`, `effects.sharpen False`, `graphics.fov 75`,
`graphics.hud False`. The same command lists every rendering convar with its rsf-game equivalent
(`--fov`, `--lod-bias`, fixed behaviour, or UNMAPPED).

## The capture session (user steps)

Do not change anything in the client between scenes. Rust and our server run on this machine
only (loopback); the server needs no EAC (`docs/server/REAL-CLIENT-JOIN.md`).

1. **Checklist** (once per session):
   `task fidelity -- settings data/fidelity/tier1.toml --out out/fidelity/checklist-tier1.md`.
   In the game's options: windowed (or borderless) with a 1280x720 client area, the aspect ratio
   must be 16:9, since `compare` resamples sizes but cannot fix aspect.
2. **Server with the director** (one run per session: the director plays its scenes once):

   ```
   cargo run -p rsf-server --release -- +rsf.map out/m2/proceduralmap.1000.12345.289.map ^
     +rsf.save out/m2/proceduralmap.1000.12345.289.sav +server.ip 127.0.0.1 +server.port 28015 ^
     +rsf.director data/fidelity/tier1.toml
   ```

   The log shows `director: 5 scenes, signals to out/fidelity/signal.jsonl`.
3. **Window capture**, in a second shell, before joining:
   `task fidelity -- capture data/fidelity/tier1.toml --run out/fidelity/run1`
   (it waits for signals; window title `Rust`, class `UnityWndClass`; `fidelity windows` lists
   titles if it cannot find the window).
4. **Join**: start Rust from Steam, F1, `client.connect 127.0.0.1:28015`. Once in the world, type
   the checklist's F1 lines (`graphics.hud False` at least), close the console, wake up (Space or
   click, if not awake already), then do not touch mouse or keyboard. Keep the window visible and
   not minimized (PrintWindow copes with being covered; minimised windows have no frame).
5. **Automatic**: the director waits `start_delay_ms` (30 s) after the player wakes, then per scene
   sets weather and time, teleports, sets the view, waits `settle_ms` (5 s). Before capturing it
   checks every player's own reported pose (position and aim angles from their ticks); a player
   more than 1.5° or 0.75 m off gets the pose re-sent (up to 3 times, 1.5 s each; logged as
   `director: <scene> player <id> is … off the scene pose`). Then it writes `capture` with each
   player's pose and holds 2 s. The capture tool saves `out/fidelity/run1/vanilla/<scene>.png`
   plus `<scene>.json` (about 15 ms per grab) and exits on `done` (exit 1 if any grab failed).
   Then quit Rust.
6. **Our frames**: restart the server exactly as in step 2, then

   ```
   cargo run -p rsf-game --release -- --connect 127.0.0.1:28015 --auth dev ^
     --fidelity data/fidelity/tier1.toml --shot-dir out/fidelity/run1/ours
   ```

   Add `--fov <deg>` when the real client ran with its own `graphics.fov` (the scene file's `fov`
   is only the default). rsf-game hides its HUD, sets the preset's MSAA, FOV and window size,
   follows the server's ForcePositionTo / ForceViewAnglesTo and EnvSync clock, captures on each
   `capture` signal once its loading is idle (writing `<scene>.json` with its FOV and pose), and
   exits on `done`. (Without a server: `--map <file.map>` renders the same
   viewpoints offline, but without network entities, so trees, ores and crates are missing.)
7. **Compare**: `task fidelity -- compare data/fidelity/tier1.toml out/fidelity/run1`. It prints one
   line per scene and writes `out/fidelity/run1/compare/index.html` (frames, heatmaps, verdicts),
   `report.md` and `report.json`. Exit 0 = every scene passed or is allow-listed, 1 = a miss,
   2 = bad input.

Frames from before sidecars existed: pass each side's FOV explicitly, e.g.
`--reference-fov 90 --ours-fov 90`.

## Frame sidecars, FOV and poses

Every captured PNG has a `<scene>.json` (`tools/fidelity/src/meta.rs`): `fov_v` (vertical, the
configured value; rsf-game's `--perturb fov` is deliberately not recorded, so the self-test still
sees it), `fov_source` (`--fov`, `client.cfg`, `scene file`), size, the client's own pose
(rsf-game), and `server_poses`: what the director saw of each player at the capture signal.

`compare` takes each side's FOV from `--reference-fov`/`--ours-fov`, else the sidecar, else the
scene file, and zooms ours about the centre to the reference's FOV before measuring
(`k = tan(fov_ours/2) / tan(fov_ref/2)`; uncovered borders are masked). Rust's `graphics.fov` is
the **vertical** FOV, like Unity's `Camera.fieldOfView` and Bevy's: run1's matching scenes at 90
on both sides align with scale 0.995–1.002 (a horizontal 90 would be ~59° vertical at 16:9, a
1.75× scale error).

Two checks stop compare from reporting plausible-looking geometry numbers on frames that show
different views (status FAIL, one miss, every number in the table replaced by "views differ"):

- `pose`: the sidecars' poses (each side's own pose, or the single server pose) differ from the
  scene or from each other by more than 3° or 1.5 m.
- `view_match`: the alignment is not trustworthy: gradient NCC at the best warp below 0.2, the
  coarse-search peak less than 0.15 above the mean of its search window (a flat correlation
  surface), or the best scale/shift at the search bounds. Calibration on run1: different views
  NCC 0.07–0.08, margin 0.04–0.09; matching views NCC 0.35–0.46, margin 0.22–0.35.

Parallax tiles count only with a distinct peak (margin 0.25 over its ±48 px neighbourhood)
strictly inside their search window (the global search range + 48 px); water and sky otherwise
produce boundary peaks that read as 50 px of parallax. The global warp is fitted on the largest
group of tiles that agree (RANSAC over tile shifts, `align_tiles.rs`): a camera offset moves
near grass ten times more than the hill behind it, and fitting the whole frame let the
high-contrast grass drag the shift to −80 px and bend the scale (the self-test's spawn_square
camera row, scale 0.985).

## Scene files

`data/fidelity/tier1.toml` (checked by `task fidelity -- check <file>`):

- `[run]`: `map`, `preset` (key into `presets.toml`), `fov` (vertical, one per run: not
  server-settable), `width`, `height`, `signal_file`, `start_delay_ms`, `hold_ms`.
- `[defaults]`: `time` (hours), `date` ([y, m, d], sun declination), `settle_ms`, `weather`
  (`weather.<key>` overrides; pin every chance to 0 and `clear_chance` to 1 so nothing random
  starts), `masks`, `[defaults.pass]` thresholds.
- `[[scene]]`: `name`, `pos` ([x, z] stands on the terrain via the server's height map; [x, y, z]
  exact feet position), `yaw` (Unity: 0 = +z north, 90 = +x), `pitch` (positive looks down), and
  any default overridden per scene. `masks` are `[x, y, w, h]` fractions of the frame, excluded
  from every metric. `tier1.toml` masks the vanilla HUD (crosshair, compass strip, vitals,
  hotbar, debug text), measured at 1366x768; fractions scale with resolution at 16:9 (Unity's UI
  scales with the frame there), so other aspect ratios need their own masks.

Signal file: JSON lines `{"seq", "event": start|scene|capture|done, "scene", "t_ms", "run",
"hold_ms"}`; the director truncates it at startup; readers tail it from its current end.

## Metrics and how to read them

Ours is resampled to the reference's size; masked pixels are copied from the reference so they
affect nothing.

| Metric | Definition | Fails when | Reads as |
|---|---|---|---|
| `de_mean`, `de_p95` | CIEDE2000 per pixel, sRGB -> linear -> XYZ (D65) -> Lab; mean and 95th percentile | above limit | colour/material differences; the ΔE heatmap (white = 30+) shows where |
| `ssim` | SSIM on Rec.709 luma (11-tap Gaussian, sigma 1.5); `ssim_ms` = weighted SSIM over 3 dyadic scales (reported only) | below limit | structure/texture detail differences; `1 − SSIM` heatmap |
| `edge_f1` | Sobel edges, strongest 8 % per frame, matched within 1 px; F1 of precision/recall | below limit | geometry missing/extra or misplaced; edge overlay (red ref, green ours, yellow both) |
| `shift_px` | global similarity warp on gradient magnitude, coarse-to-fine NCC search, sub-pixel fit: `ours(c + s·(p − c) + d) ≈ ref(p)` | `|d|` above limit | view direction mismatch; converted to `yaw_err_deg`/`pitch_err_deg` |
| `scale_err` | `|s − 1|` of that warp | above limit | FOV mismatch; converted to `fov_ours_deg` |
| `parallax_px` | residual shift of each of 4x3 textured tiles after the global warp, largest | above limit | camera position mismatch (near and far content disagree) |
| `exposure_ev` | log2 of mean linear luminance ratio, ours / reference | `|ev|` above limit | brightness/exposure; after tonemapping a ×1.2 exposure shows as ×1.08–1.12 |

Diagnosis (`likely:` lines) names geometry causes first (FOV, view direction, position), then
exposure, then colour/material or structure when no geometry metric failed. Fix geometry before
reading the colour metrics: a misaligned frame makes every per-pixel metric meaningless.

Allow-list `data/fidelity-allow.toml`: `[[allow]] scene = "<name>|*", metric = "<metric>",
reason = "<one line>"`. A failing metric with an entry makes the scene ALLOWED (exit 0); unused
entries are reported. It is empty until the first real capture: every gap starts as a failure.

## Self-test (2026-10-19)

`task fidelity:selftest`: rsf-game renders `selftest.toml` offline twice (base, base2), then once
per perturbation (`rsf-game --perturb`); each is compared with base under strict thresholds. All
rows passed (the perturbation was caught by its metric and by no forbidden kind):

| Perturbation | Scene | Caught by | Key values |
|---|---|---|---|
| none (base2) | hill_slope, spawn_square | nothing fails | ΔE 0.13/0.00 and 0.00/0.00, shift 0, scale 1.0000 |
| FOV +2° | hill_slope / spawn_square | `scale_err` (no exposure) | scale 0.9650 / 0.9649 (true 0.967), shift 0.1 px |
| camera +0.5 m right | hill_slope | `parallax_px`, `shift_px` | parallax 24 px, shift −1.6 px, scale 0.9999 |
| camera +0.5 m right | spawn_square | `parallax_px`, `shift_px` | parallax 80 px (near plants), shift −9.5 px (hill), scale 0.9997 |
| exposure ×1.2 | hill_slope / spawn_square | `exposure_ev` (no geometry) | SSIM 0.977 / 0.993 |
| `grey=rock` material | hill_slope / spawn_square | `de_mean`, `de_p95` (no geometry) | ΔE p95 5.7 / 39.5 |

Rerun 2026-10-23 (`selftest.ps1 -Target target-fix -Out out/fidelity/selftest-fix`). Before the
tile-consensus fit the spawn_square camera row locked onto the near plants (shift −80 px) and
failed `scale_err` (0.985), and the FOV rows read 0.950/0.959 (the scale scan ran at the
whole-frame coarse shift, which sat on near content).

Rerun 2026-10-24 (`selftest.ps1 -Iter -Target target-rdc`: `cargo fid` binaries, no release
build): every row passes and base vs base2 is pixel-identical (ΔE 0.00/0.00, SSIM 1.000 on both
scenes). Before, hill_slope's base2 failed SSIM (0.970, all in the ocean band): wave time was
`Time` elapsed since launch, so each run captured another wave phase (grass wind too). Fidelity
mode now pauses `Time<Virtual>` at 0 (`pin_animation_clock`; bevy's shader `globals.time` follows
it); pacing, settle and auto exposure stay on `Time<Real>`. Offline scenes also apply their
`weather` overrides now (`SceneWeather`), as the live director's replicated convars do.

Live check (2026-10-19): our server with `+rsf.director` (3 scenes) and rsf-game joined with
`--fidelity`: Start, per scene weather broadcast, teleport, `server set view to yaw … pitch …`,
capture, Done; rsf-game wrote all three frames (with the save's trees) and exited. The capture tool
was driven by the same director (headless `rsf-client` as the player) against an ordinary window:
both scenes grabbed in 12–14 ms, exit 0. PrintWindow captured an occluded Explorer window
correctly; it fails on elevated windows (Task Manager), which Rust is not.

## First real session (run1, 2026-10-19)

The user's own settings: `graphics.fov 90`, HUD on, 1366x768; ours re-rendered with `--fov 90`
(1280x720, resampled) against the same vanilla frames, compared with `--reference-fov 90`.

| Scene | Sent yaw | Vanilla compass | Result | Notes |
|---|---|---|---|---|
| beach_inland | 270 | ~115 | FAIL `view_match` (NCC 0.07) | vanilla off pose |
| beach_sea | 90 | 90 | FAIL colour | ΔE 15.1/28.2, SSIM 0.60, shift −0.3,0 px, scale 0.996, exposure −0.87 EV |
| hill_slope | 0 | ~245 | FAIL `view_match` (NCC 0.08) | vanilla off pose |
| spawn_square | 180 | 180 | FAIL colour/structure | ΔE 14.0/31.0, SSIM 0.43, shift +0.2,+0.3, scale 1.002, −0.28 EV |
| beach_evening | 270 | 270 | FAIL colour | ΔE 20.4/34.0, SSIM 0.57, shift −2.1,−0.8, scale 0.995, −1.35 EV |

Findings: rsf-game applied every pose exactly as sent (its log: `server set view to yaw … pitch
…` per scene; its beach_inland at yaw 270 is the same view as vanilla's beach_evening at yaw 270).
The real client honours ForceViewAnglesTo yaw and pitch (3 of 5 frames exact, horizons match), but
two vanilla frames were captured at another heading. That run had no pose recording yet, so the
cause (mouse input, or the client dropping the RPC around a long teleport) is unknown; the director
now re-asserts drifted poses and records each player's pose, so the next session settles it. Our
first pass also ignored `--fov` in fidelity mode (rendered 75 against vanilla's 90); fixed. On the
matching scenes geometry is within 0.1° and 0.5 % of scale, so the remaining misses are rendering:
ours is 0.3–1.35 EV darker and differs in colour (sky, water, foliage; see the heatmaps).

## RenderDoc path

Frame captures localise a divergence per pass, per draw, and inputs vs maths. The tooling is
built and validated on captures of our own processes; **capturing the real client is blocked by
Easy Anti-Cheat and nothing here works around it.**

### Vanilla client: blocked (2026-10-23)

Steam starts `Rust.exe`, the EAC bootstrapper (`EasyAntiCheat/Settings.json`: `"executable":
"RustClient.exe"`), which starts `RustClient.exe`; the client then initialises EOS anti-cheat
itself (`[EAC] Loading EasyAntiCheat` in `output_log.txt`). Steam's launch options for 252490
(appinfo) are `rust.exe` with `-logfile output_log.txt -timestamps [-disable-gpu-skinning]
-rrp.enabled 1`; there is no official non-EAC launch. Launching `RustClient.exe` directly from
RenderDoc skips the bootstrapper, and launching `Rust.exe` with child hooking injects RenderDoc
into the protected client: both evade or tamper with EAC, so neither is done or recommended.
Until a sanctioned way to run the client under a graphics debugger exists, vanilla evidence stays
window capture + offline bytecode (`rsf-shader-dump`, the shader oracle).

### Session runbook (for a client that can legitimately run under RenderDoc)

Everything after step 1 is tested on self-captures. Step 1 is the blocked part: do it only with a
client start that does not bypass or inject into EAC.

1. Client under RenderDoc, tier-1 settings (§ capture session steps 1 and 4: checklist, 16:9
   window, F1 lines).
2. Server with the director (§ capture session step 2), `data/fidelity/tier1.toml`.
3. Second shell: `fidelity rdc trigger --signals out/fidelity/signal.jsonl --out out/fidelity/run2/rdc`
   (connects within 60 s, captures each scene, exits after `done`). Join and wait as in step 4–5.
4. Per scene: `fidelity rdc export out/fidelity/run2/rdc/<scene>.rdc --draws top:5` (heaviest
   draws), and once with `--draws instanced:20 --out out/fidelity/run2/rdc/<scene>-foliage` (the
   most-instanced draws: grass and ground plants).
5. Ours: restart the server, `rsf-game --connect … --fidelity data/fidelity/tier1.toml --shot-dir
   out/fidelity/run2/ours --dump-passes`.
6. Per scene: `fidelity passes out/fidelity/run2/rdc/<scene> out/fidelity/run2/ours --scene
   <scene>` (set `[depth]` in `data/fidelity/passes.toml` from step 7's `_ProjectionParams` first).
7. Per draw: `shader-oracle replay --draw out/fidelity/run2/rdc/<scene>/draws/<eid>
   --ours-inputs out/fidelity/run2/ours/passes/<scene>/inputs.json` (add `--material <name>` once
   the scan names it).
8. **Foliage `_BaseColor`** (open question from the oracle re-check): `shader-oracle scan --export
   out/fidelity/run2/rdc/<scene>-foliage --shader Foliage --field _BaseColor --reg ps:cb0:299`
   prints each draw's shader and `_BaseColor` both by name and as raw `cb0[299]`; the ground_plants
   draw's `cb0[299].yzw` is the value to report (cross-check against the material's serialized
   `_BaseColor` and the oracle's `--raw-color` result).

### Tools (RenderDoc 1.46, `winget install BaldurKarlsson.RenderDoc`)

| Command | What |
|---|---|
| `fidelity rdc trigger --signals <signal.jsonl> --out <dir>` | connects to the program running under RenderDoc, `TriggerCapture` on each director `capture`, copies `<scene>.rdc`, exits after `done` once every capture is in (`trigger.log`) |
| `fidelity rdc export <x.rdc> [--draws eid,eid\|top:N] [--targets main\|all]` | `actions.json`; `passes.json` + `passes/<nnn>-<label>/<slot>.exr` (every target at the end of each pass, float EXR, main-resolution targets unless `all`); `present` = the presented buffer; `draws/<eid>/` (below) |
| `rsf-game --fidelity … --signals` | offline rsf-game writes the run's signal file itself (start/scene/capture/done, holds `hold_ms` after each capture and after `done`), so trigger.py and `fidelity capture` work without a server |
| `renderdoccmd capture -w -d <repo> <exe> <args>` | launches a program under RenderDoc (env is inherited: `WGPU_BACKEND=dx12` for rsf-game) |

Both `rdc` commands run `tools/fidelity/rdc/*.py` inside `qrenderdoc --python` (the only place the
Windows build ships the `renderdoc` module; Python 3.8, no `__file__`/argv, stdout discarded):
inputs travel in `RDC_*` variables, logs go to files, scripts end with `os._exit`. A pass is a run
of consecutive draws with the same marker path and output targets (multi-draw parents such as
`ExecuteIndirect` are not regions). A draw dump (`rdc_draw.py`) holds the VS/PS bytecode and
disassembly, every bound constant buffer's bytes, every bound texture subresource in its own
format, samplers, vertex/index buffers with the input layout, fixed-function state, and each
target before and after the draw (raw + EXR).

Iteration: `cargo fid` (§ Iteration loop) builds the binaries;
`tools/fidelity/rdc/selfcapture.sh <target>/iter` runs capture → export (`--draws top:3`) →
per-pass self-check in one go (with the Windows SDK's DXC when present: wgpu's default FXC made
an offline DX12 run 27 s against 7.5 s). Offline frames wait for Bevy's pipeline compilation
(`fidelity_mode/pipelines.rs`), so a slow first compile no longer yields clear-colour frames.

### Self-capture validation

rsf-game offline (DX12, `--signals --dump-passes`, `out/fidelity/rdc-self/`): trigger connected,
both scenes captured and copied; export of spawn_square: 7282 actions → 34 passes (shadow
cascades, `main_opaque_pass_3d`, `main_transparent_pass_3d`, RustPost, upscaling, present) in
35 s; draw 22033 (81834 indices) dumped with named cbuffers (wgpu keeps reflection), 29 textures
(BC3_SRGB, BC1, R8G8, cube arrays), samplers and both targets. `fidelity passes` of that capture
against the same run's dump: pre-post HDR mean abs 1e-4 per channel, ratio 1.000, SSIM 0.996
(grass wind between the two frames); depth p95 relative error 3e-4; presented frame vs PNG
SSIM 1.000. D3D11: `ORACLE_RDOC=1 renderdoccmd capture … shader-oracle run --material
steel_pillars_bld` captures the oracle's reference draw (real Rust/Standard DXBC); its replay is
under § Captured draws.

Gotchas: captures of rsf-game run 1–3 GB (every resident texture; delete `rdc-self/rdc/*.rdc`
after exporting, the disk filled once); under RenderDoc the first pipelines compile slowly (the
first scene rendered the clear colour before the pipeline gate; re-run 2026-10-24: hill_slope
waited ~40 s after loading and captured full geometry, pass self-check SSIM 0.998); running
it while the real client is open runs out of GPU/commit memory; RenderDoc's first-run analytics/tips dialogs block `qrenderdoc --python` until
`%APPDATA%\qrenderdoc\UI.config` has them answered.

## Per-pass diff

`fidelity passes <rdc-export> <rsf-game-shot-dir> --scene <name> [--map data/fidelity/passes.toml]`
compares each mapped pass: per-channel mean/bias/ratio/abs/p95/RMSE/correlation of the decoded
values, the frame metrics (SSIM, edge F1, alignment; exposure and ΔE for colour) on a display
transform shared by both sides (HDR: Reinhard at 0.18 / vanilla's mean luminance), normal angle
for G-buffer normals (`fidelity::gbuffer`, shared with the oracle), relative eye-depth error and
sky agreement for depth. Masks `sky`/`geometry` come from both sides' depth (vanilla: far plane;
ours: the dome distance in `inputs.json`). Writes `report.md`, `report.json`, per-pass
`-ref/-ours/-ssim.png`. Ours come from `rsf-game --fidelity … --dump-passes`:
`<shot-dir>/passes/<scene>/{hdr_prepost,depth}.exr` + `inputs.json`.

| Vanilla pass (RRP, D3D11) | Target | rsf-game | Status |
|---|---|---|---|
| GBuffer RT0 / RT1 (R8G8B8A8_SRGB) | diffuse, occlusion / F0, smoothness | `gbuffer0/1.exr` (RRP path) | compared |
| GBuffer RT2 (A2B10G10R10) | 12-bit octahedral normal, material tag | `gbuffer2.exr` | compared |
| GBuffer RT3 = colour attachment | indirect diffuse + emission | `gbuffer3.exr` (emission only, as vanilla with deferred indirect on) | compared |
| GBuffer depth (D32, reversed-Z) | depth | `depth.exr` (reversed-Z, infinite far) | compared |
| Deferred Lighting / Deferred+ Lighting | light accumulation | `light_accum.exr` | compared |
| Skybox | sky over the cleared accumulation | `hdr_prepost.exr`, sky mask | compared |
| Opaque Geometry | opaque HDR | `hdr_prepost.exr`, geometry mask (ours includes water/transparent) | compared |
| Transparent / Refractive Geometry | pre-post HDR | `hdr_prepost.exr` | compared |
| Post FX … Back Buffer Blit, present | post output | the scene PNG | compared |

Our G-buffer and light-accumulation dumps exist on the RRP path (`crate::rrp`, default), in
vanilla's encoding so the same decode applies. Marker names come from the RRP decompile (pass order:
`CameraRenderer.DeferredRenderPath`); confirm them on the first real capture, and set
`[depth] vanilla_near/far` from that capture's `_ProjectionParams`. RRP's Skybox pass never runs
for the main camera (TOD forces `clearFlags` Color): the visible sky is the TOD Scattering blit,
which the reference exports under a label containing "Skybox".

## Vanilla reference renderer

The real client cannot be captured (EAC), so `shader-oracle reference` renders the vanilla side
offline: the scene rsf-game drew (`--dump-passes` writes `drawlist.json`: camera and every drawn
prefab submesh and grass instance with its install mesh/material and Unity matrix; plus
`inputs.json` and `sky_cube.exr`), drawn on D3D11 with the client's own DXBC: each material's
G-buffer variant, RRP's indirect and directional deferred lighting, TOD's scattering sky.
Runtime values (sun, ambient SH, TOD sky, sky reflection) are ours, so differences are maths and
pass structure. Mechanics and limits: `tools/shader-oracle/README.md` § Reference scenes.

```
rsf-game --map out/m2/proceduralmap.1000.12345.289.map --fidelity data/fidelity/tier1.toml \
  --shot-dir out/fidelity/ref/ours --dump-passes
shader-oracle reference --passes out/fidelity/ref/ours/passes/<scene> --sun-scale 3.14159 \
  --out out/fidelity/ref/reference-pi/<scene>
fidelity passes out/fidelity/ref/reference-pi/<scene> out/fidelity/ref/ours --scene <scene>
```

`--sun-scale 3.14159`: RRP's Lambert divides by pi, rsf-game's calibrated sun assumes Unity's
built-in convention; with pi, standard surfaces agree (ours / reference median 1.04 and 0.90).
So the calibrated `SUN_SCALE` 0.13 stands for a vanilla runtime light intensity of ~pi x that.

First run (2026-10-24, offline tier-1 dumps, fov 75; every draw ran a keyword-exact vanilla
variant; transparent/decal draws skipped):

| Scene | Draws | depth SSIM | sky (both-sky px) | opaque_hdr (pi) | ours/ref standard | ours/ref foliage |
|---|---|---|---|---|---|---|
| spawn_square | 10933/10982 | 0.911 | 15 % of frame, ratio 1.00, ΔE 0.0 | SSIM 0.54, -0.10 EV, ΔE 9.4 | 0.84 (median 1.04) | 2.03 documented, 0.65 raw |
| hill_slope | 11489/11509 | 0.948 | 42 %, ratio 0.91-0.96, ΔE 1.2 | SSIM 0.73, -0.15 EV, ΔE 6.6 | 0.98 (median 0.90) | 289 px only |

- Our sky (rust_sky.wesl) matches vanilla's Scattering pass exactly above the horizon.
- Depth/opaque numbers are dominated by the missing terrain (the reference shows sky there) and
  missing shadows; `pre_post_hdr` also has our water. (G-buffer and light accumulation: § RRP
  deferred path.)
- Foliage: with Unity's documented `_BaseColor` upload, vanilla's own lighting (indirect SH +
  probe and the translucency term included) leaves ground plants at ~1/2 of our calibrated
  brightness while standard surfaces match; transmission adds little (direct/albedo 0.27
  foliage vs 0.32 standard). With the raw upload (`--raw-color _BaseColor`, = production's 3.3x)
  they come out 1.3x brighter than ours relative to standard surfaces. The calibrated multiplier
  is therefore not standing in for missing transmission or indirect light: the shortfall is the
  albedo upload itself (or an unmodelled runtime input), and the truth lies near the raw upload.
- Seen in the frames: backlit rock faces are much darker in the reference than ours (hill_slope
  foreground); the reference's rocks are darker and more contrasted in general.

Remaining: water/transparent and forward passes, the blue-noise texture of the shadow filter
(§ RRP shadows has the shadow pass), local lights, bloom (off in tier 1), GGX-convolved probe
instead of box mips, the foliage instancing variant, shore wetness on terrain.

### Terrain and post in the reference (2026-10-24)

Terrain: the reference reads the dump's `.map` (`drawlist.json terrain_map`) and the install's
TerrainConfig and sets what C# sets (TerrainMeta.BindShaderProperties + the per-splat/biome
colour, overlay and UV-mix constants), binds the map textures as the client builds them
(control/biome/alpha, and the height map's half-resolution normal texture, rsf-physics
`terrain::normal_texture`), and draws the full-resolution "terrain" mesh with `Terrain.v3`'s
G-buffer pass and `ShadowCaster` (README § Reference scenes). Terrain Blend prefabs render with the
same globals. `--terrain-forward` is no longer needed for comparisons.

Post: RRP's `Post FX Stack` LUT bake ("Color Grading Custom") and "OverlayUber" on the reference
frame, with rsf-game's exposure and grading values (inputs.json), into an 8-bit sRGB back
buffer: `fidelity passes` row `post_output` (vs our scene PNG). `--post-input ours` runs it on our
`hdr_prepost.exr` instead (post maths only): spawn_square SSIM 0.999, -0.01 EV, ΔE 0.4 with split
toning's grey uploaded raw; with Unity's documented linearisation (0.5 -> 0.214) vanilla would sit
0.64 EV below ours. Split toning follows auto exposure, so no light calibration absorbs it, and
our frames are within ~0.2 EV of the vanilla screenshots: the upload is raw (`loop.sh` passes
`--raw-color _SplitToningShadows,_SplitToningHighlights`).

Per-pass, default rsf-game (terrain in the G-buffer, shadows on), ours / reference on shared
standard surfaces (light accumulation, mean / median):

| | spawn_square before -> after | hill_slope before -> after |
|---|---|---|
| depth SSIM | 0.823 -> 0.995 | 0.871 -> 0.998 |
| light accumulation, standard | 0.62 / 0.57 -> 1.02 / 1.00 (606k px) | 0.98 / 1.00 (203k px) -> 1.08 / 1.00 (529k px) |
| gbuffer_diffuse SSIM | 0.559 -> 0.761 | 0.975 (no terrain) -> 0.769 |
| opaque_hdr SSIM / EV | 0.604 / -0.21 -> 0.744 / +0.16 | 0.738 / +0.04 -> 0.752 / +0.12 |
| post_output SSIM / EV | — -> 0.759 / +0.11 | — -> 0.780 / +0.01 |

Terrain alone (`-- --no-world --no-grass`, both sides): ratio 1.00 (median 1.00), G-buffer SSIM
0.97-0.999 per term, light accumulation 0.975, post_output 0.976 / 0.907 (hill_slope: sky
differences). Before the rsf-game port the mixed scene read 1.12 / 1.22 on standard surfaces.
What still differed in the full frames: Terrain Blend rocks (ported below), foliage
(`_BaseColor`, below), and distant flowers ours draws that the reference's foliage does not show.

rsf-game's terrain now follows `Terrain.v3`'s G-buffer pass (`rust_terrain.wesl`): layer UVs from
the terrain corner, the UV-mix second tiling faded by eye distance, per-layer metallic and F0
(`SpecularReflectivity` x 0.08, overlays to 0.04), diffuse x (1 - metallic)(1 - max F0), normals in
the frame of the map normal texture. Vanilla screenshots (offline, fov 90, as § RRP deferred
path) ΔE mean / EV: beach_sea 9.00 / -0.07, spawn_square 11.36 / -0.29, beach_evening 11.00 /
-0.22 (before: 8.88 / 10.87 / 10.99). The grass layer's metallic 0.35 darkens terrain ~0.1 EV;
the reference says that is vanilla's maths, so the shortfall vs the screenshots is an input
(raw splat colours gave 9.24 / 11.29 / 11.43; the client linearises them: § Terrain Blend and
colour uploads).

### Terrain Blend and colour uploads (2026-10-24)

rsf-game's Terrain Blend (rocks, cliffs) now follows its G-buffer PS: base, detail and a
secondary detail (`_SecondaryDetail_*`; each detail's occlusion is its albedo's alpha; with
`_UVSec` 1 both details' normals are in a screen-derivative UV1 tangent frame, the secondary
whatever its own UV set), then the terrain meld: the full terrain splat stack at the fragment
(`rust_terrain_splat.wesl`, shared with the terrain; bindings 130..138, `terrain/binding.rs`)
replaces diffuse albedo (x (1 - metallic)), specular (terrain F0), smoothness, occlusion and the
normal by w = min(|k x source x (factor + 1)|^falloff, 1), k = saturate(N . direction) with
`_TerrainLayer_BlendDetail`, else the composite splat height; source = vertex alpha, vertex red or
`_TerrainLayer_BlendMask`.r per keyword (`material/terrain_layer.rs`). Not ported: the variant
without a blend keyword (height above terrain; draws no meld), shore wetness, wetness layer.

Oracle (`sweep --sample 10 --set _TerrainLayer_BlendFactor=-1`: the meld needs the scene's
terrain): 8/10 exact (the two misses are `_SHOREWETNESSLAYER_ON`); before, detail occlusion, the
secondary detail and the UV1 frame were missing (normal p99 ~1.5 on 7/10). Standard 26/30,
4-Way 9/10, Blend Layer 12/12 after the shared detail rewrite (specular-setup overlays now scale
the specular colour). Scene, Terrain Blend draws only (`reference --only`), ours / reference on
shared surfaces, light (diffuse) mean / median: hill_slope 1.20 (1.22) / 1.04 -> 0.99 (0.91) /
1.00; spawn_square 1.06 (1.10) / 1.00 -> 0.96 (0.95) / 0.99. Full hill_slope passes: G-buffer
normal SSIM 0.783 -> 0.847, smoothness 0.630 -> 0.799, light accumulation 0.715 -> 0.736,
post_output 0.780 -> 0.796. Residual on the rocks: diffuse mean 0.91 (median 0.98), F0 brighter (resolved: § Error
attribution).

Colour uploads, from the client binary (26140533, static IL2CPP analysis; `out/il2cpp/26140533`,
tools in `out/il2cpp/tools`): `Shader.SetGlobalColor` and `SetGlobalVector` are one function
(identical-code folding), so globals are linearised only by explicit code. The client's terrain
texturing loop applies `GammaToLinearSpace` to the splat base colours (linearised, as assumed)
and again to the overlay colours `Get*OverlayConstants` already returned `.linear` (linearised
twice: rsf-game and the reference now do both). Core/Foliage `_BaseColor`: no client code writes
it, and its property flags are HDR only (no Gamma), so Unity uploads it linearised. That
documented upload leaves foliage ~3x darker than vanilla's frames (fov-90 screenshots, ΔE
9.01 / 11.10 / 10.88 -> 10.57 / 13.04 / 11.63), so `base_color_multiplier` stays as a
calibration for an unidentified factor elsewhere, not as the upload.

Vanilla screenshots (offline, fov 90) ΔE mean / EV, before -> after this section: beach_sea
9.00 / -0.07 -> 9.01 / -0.07, spawn_square 11.36 / -0.29 -> 11.10 / -0.34, beach_evening
11.00 / -0.22 -> 10.88 / -0.22 (SSIM 0.567 / 0.489 / 0.565 -> 0.567 / 0.520 / 0.572).

`--only <shader or material name>` draws one family or material (per-family breakdowns; the
depth-agreement mask drops what the missing draws uncover). The per-class lines compare our
`light_accum.exr` (else `hdr_prepost.exr`) and `gbuffer0.exr` with the reference.

### Error attribution (2026-10-24)

`fidelity attrib <scenes.toml> <run> [--reference-fov 90] [--far-m 300] [--scenes a,b]
[--passes <dir>] [--out <dir>]` splits each scene's vanilla-vs-ours ΔE by what our frame shows
there. Ours must be rendered with `--dump-passes` (default `<run>/ours/passes/<scene>/`).
Classes (`tools/fidelity/src/attrib/classes.rs`): our G-buffer shaders write a class id into
bevy's lighting-pass-id target, unused on the RRP path (`class.exr`: 1 standard, 2 Terrain
Blend, 3 prefab foliage, 4 terrain); grass is a foliage G-buffer tag over a non-foliage id (the
grass pass writes no id); sky = the dome's depth; water = the ocean plane hit in front of the
opaque depth (the ocean writes no depth); land past `--far-m` = distant. The map is projected
with compare's own resize and FOV zoom. Per class: area, ΔE mean and share, bias ours − vanilla
(L*, C*, a*, b*, EV), SSIM, and ΔE after removing the class's mean Lab offset and after removing
it per 48 px tile. The per-tile remainder is texture, structure and placement (content): two
equivalent renders whose grass blades, waves and texels don't coincide keep it, so only the
removed part ("shade") is what a rendering fix can win. Outputs `<out>/attrib.md|json` and per
scene `.classes.png`, `.de.png` (class borders), `.de_local.png` (content residual), `.dl.png`
(L* bias, red = ours brighter).

Offline tier-1 frames at fov 90 vs run1 (`out/fidelity/attrib/final`), after the Terrain Blend
fix below; → ΔE = the class's contribution to the frame's mean ΔE:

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

Read with the frames: water is rendering (ours darker and bluer; vanilla's reflects the bright,
clouded sky; at evening the largest single term). Land is uniformly darker on spawn_square
(terrain, rocks, plants −0.5 to −1 EV in `.dl.png`) while every G-buffer term and the light
accumulation match the reference there: an input (sun/ambient level, exposure), not maths;
vanilla's tall grass is also redder (Δa* −8). Sky is content: clouds (VolumeClouds, not
rendered) and the server-spawned trees offline frames lack. Grass and flowers are content
(22–42 % shade; placement seeds are runtime values, the heather patch on spawn_square is absent).

Terrain Blend meld: the meld reads `_Layer<i>_{Factor,Falloff,Smoothness,SpecularReflectivity,
Metallic}`, which Terrain Blend materials don't carry and the server decompile never sets
globally. The reference therefore melded with all of them 0 (F0 0, metallic 0, hard layer
blend): that was the "+0.65 EV G-buffer F0" (hill_slope; +0.95 EV on Terrain Blend draws, ours
0.045 tinted vs reference 0 or 0.033). Vanilla frames decide between the readings (ΔE
beach_sea / spawn_square / beach_evening): as before (terrain metallic + tinted F0) 9.01 / 11.10
/ 10.88; F0 0 and metallic 0 9.02 / 11.24 / 10.88; metallic 0 with the terrain's grey F0 9.01 /
10.92 / 10.88 (spawn_square's rocks ΔE 11.90 → 11.13, ΔL* −8.7 → −7.7). The client's strings
name per-layer Factor, Falloff, SmoothnessMult and SpecularReflectivity, without Metallic. So
rsf-game's meld drops the terrain metallic (`rust_surface.wesl terrain_meld`) and the reference
sets those four from `Terrain.v3` as globals (`refscene/terrain/mod.rs layer_globals`): assumed,
not traced in the client code. hill_slope passes before → after: G-buffer diffuse SSIM 0.763 →
0.953 (−0.19 → +0.01 EV), F0 0.641 → 0.954 (+0.65 → +0.10 EV), smoothness 0.799 → 0.923, light
accumulation 0.736 → 0.954, post_output 0.796 → 0.927; Terrain Blend surfaces ours / reference
1.00 on diffuse, F0, smoothness and occlusion (hill_slope, spawn_square). spawn_square
post_output SSIM 0.789 (ours fixed, old reference) → 0.840.

## RRP deferred path (rsf-game, default)

`crate::rrp` replaces bevy_pbr lighting for opaque geometry; `--lighting pbr` keeps the old
forward path for A/B. Opaque RustSurface materials, grass (`grass/render/deferred.rs`) and the
terrain write Rust's G-buffer (`rrp_gbuffer.wesl`: RT0..RT3 bit-packed into bevy's Rgba32Uint
deferred target, RT3 emission as RGB9E5); one fullscreen pass (`rrp_lighting.wesl`) adds
emission + RRP's indirect (SH + sky probe, `pfgd_ggx`/`EnvBrdfLut` from resources.assets) + the
directional sun (pi x calibrated `SUN_SCALE`, RRP's Lambert has 1/pi) into the HDR target before
bevy's forward pass (sky dome, water, transparents), which post then reads. Sun shadows: RRP's
cascades and NGSS PCSS (§ RRP shadows).
`--no-sun-shadows` and `--terrain-forward` remain for A/B; the reference draws terrain since
2026-10-24 (§ Terrain and post in the reference), so comparisons use the default path. The table
below predates that (terrain forward on our side, none in the reference).

Vs `shader-oracle reference` (2026-10-24, tier-1 dumps, fov 75, no shadows, terrain forward;
shared surfaces = eye depths within 3 %):

| | spawn_square | hill_slope |
|---|---|---|
| G-buffer diffuse, standard: ours/ref mean (median) | 1.00 (1.00) | 1.00 (1.00) |
| G-buffer diffuse, foliage | 3.13 (3.13) | 2.84, 289 px |
| F0 / occlusion / smoothness SSIM | 1.000 / 0.999 / 0.946 | 0.999 / 0.998 / 0.998 |
| normal angle, standard: median / p95 | 5.1° / 21.7° | 0.3° / 2.5° |
| light accumulation, standard | 0.96 (0.99) | 1.00 (1.00) |
| light accumulation, foliage | 3.12 (3.12) | 6.96, 289 px |
| light_accumulation pass SSIM | 0.827 | 0.996 |

- Tolerance: G-buffer terms within 1 % of the reference (the oracle's per-material exactness
  thresholds), light accumulation within 5 % on standard surfaces. Foliage differs only by the
  albedo upload: with `--raw-color _BaseColor` (= production's `base_color_multiplier`) the
  reference gives foliage diffuse and light 1.00 / 1.00, so RRP's foliage lighting (Lambert/pi,
  translucency, EnvBRDF indirect) is reproduced exactly and the multiplier compensates nothing in
  the lighting; raw vs documented upload stays a capture question.
- spawn_square's standard normals (median 5°) are texture filtering on the grazing ground:
  `smp` samples every map with the albedo's sampler, the reference each texture with its own
  (anisotropy); the oracle's face-on quad is exact. The 289 hill_slope foliage pixels are distant
  plants with normals ~50° off: unexplained, too few to matter yet.
- Backlit rock (hill_slope, N.L < -0.1, 107k px): ours/ref 1.01 on RRP vs 0.79 on the PBR path
  (sunlit 1.00 vs 0.68 with PBR's shadows): the darker-backlit look of the reference was bevy's
  indirect model (env-map diffuse + flat ambient), gone with RRP's SH + probe indirect.
- Vanilla screenshots (`out/fidelity/final/vanilla` = run1, fov 90, offline renders with the
  scenes' weather, 2026-10-24), ΔE mean PBR -> RRP: beach_sea 9.49 -> 8.86, spawn_square 10.85 ->
  10.87, beach_evening 11.37 -> 10.99; exposure -0.11/-0.28/-0.27 -> -0.06/-0.21/-0.22 EV
  (beach_inland/hill_slope: vanilla off pose). aa3615a's live run gave PBR 9.38/12.63/11.85, HEAD
  live 9.42/11.59/11.97: no regression. Offline renders before the weather fix read 16-19 (they
  ignored the scenes' `weather` overrides, ~0.7 EV darker): compare offline numbers only with
  offline numbers of the same harness version.
- Frame time (tier1, 1280x720, interleaved runs): RRP within ±3 % of PBR (spawn_square
  12.2-13.0 vs 12.4-12.7 ms p50).
- Oracle sweeps after the port's Blend 4-Way detail fix (`_DetailApplyBeforeBlendLayers` 0 =
  detail after the layers without its normal; weight `_DetailLayer_Blend*`; mask on the detail UV
  under `_DetailMask_ST`): 4-Way 9/10 exact (was 7/10), Blend Layer 14/16, Standard 27/30
  (different random sample), Core/Foliage 3/10 under the documented upload (unchanged).

## RRP shadows

`rrp/cascades.rs` (fit), `rrp/shadow.rs` (systems, constants), `rrp_shadow.wesl` (sampling),
`rrp/caster.rs` + `rrp_caster.wesl` (caster bias), `rrp/caster_cull.rs` (per-cascade culling).
Sources: RRP decompile (`Shadows.cs`, `DirectionalShadowCascade.cs`), the client's serialized
RustRenderPipelineAsset, the sun's Light and NGSS_Directional in `BuildPlayer-Procedural Map`,
and the Directional Lighting PS variant `_SHADOW_FILTER_HIGH _SOFT_CASCADE_BLEND` (client
26140533). Working notes, asm excerpts and cb offsets: `out/fidelity/shadows/SPEC.md` (untracked).

- Settings (asset, not code defaults): max distance 1000 m, fade over the last 10 %, 4 cascades at
  ratios 0.1/0.25/0.5 (slices 100/250/500/1000 m), a 4096² atlas = 2048² per cascade (bevy's
  `DirectionalLightShadowMap` 2048, one array layer each), cascade fade 0.497 with soft blend,
  filter High. Light: bias 0.05, normal bias 0.4, near plane 0.2; NGSS softness 0.01, penumbra
  clamp [0.07, 0.30]; TOD's `ShadowStrength`.
- Fit (Unity native, reconstructed): minimal sphere around each frustum slice, ortho box of its
  diameter snapped to whole texels in light space, near plane 0.2 m past the sphere, depth range
  = diameter. bevy still renders the casters (depth clamp = vanilla's pancaking): we overwrite
  its `Cascades` after `UpdateDirectionalLightCascades`. Its caster culling already ignores the
  near plane (everything toward the sun stays), so no frustum override is needed.
- Caster culling after bevy's: Unity's blend culling (a caster inside the previous cascade's
  sphere x `shadowCascadeBlendCullingFactor` 0.303 leaves cascade i) and casters under 2 texels
  across. Frames are bit-identical with and without it (spawn_square, hill_slope); it removes ~14 %
  of the caster instances (spawn_square 9395 -> 8063 over the 4 cascades).
- Caster bias as vanilla's ShadowCaster VS (b5211): RustSurface and terrain materials use
  `rrp_caster.wesl` as their prepass vertex shader, which bevy runs only for shadow views (the
  camera's prepass is the deferred one); in directional shadow pipelines on the RRP path it moves
  the vertex in along its normal by 0.4 x 4 texels x sin θ and 0.10 m away from the sun, with
  rasterizer bias (constant -1, slope -1: `SetGlobalDepthBias(1, 1)` flipped for reverse Z). No
  receiver bias remains and no acne appears.
- Sampling: distance fade, first sphere (shrunk by 4 texels) containing the point, soft blend into
  the next cascade over the outer half of each sphere, last cascade fades at its rim; PCSS = 16
  gathers (blocker count, mean depth of all 64 texels), penumbra = mean - receiver depth clamped,
  32 compare taps at softness x penumbra (radii doubled: RRP's are in atlas UV); shadow =
  lerp(1, s, strength), applied to the direct terms.
- Deviations: a Vogel disk and interleaved-gradient rotation replace NGSS's Poisson table
  (Facepunch code, not copied) and the blue-noise texture. Not ported: the material-id 9 shadow
  cap, `_ShadowBiasScale` (the caster depth bias ramps to it above `global_ViewModelFeetPosition`
  + 1 m; assumed 1), grass casters (vanilla preset 3 has grass shadows).
- Unverified (the vanilla client cannot be captured): whether the IL2CPP client overrides the
  asset from `graphicssettings.shadowqualitypreset` (preset 3 = 600 m), Unity's exact sphere/z
  range (z range scales PCSS penumbra, though the 0.07 floor dominates at these ranges), D3D
  compare function and depth-bias state.

Results (2026-10-24, offline tier1 at fov 90 vs the vanilla run1 frames): ΔE mean beach_sea
8.86 -> 8.91, spawn_square 10.87 -> 10.90, beach_evening 10.99 -> 10.98 (bevy-cascade interim ->
RRP with receiver bias); caster bias: 8.88 / 10.87 / 10.99, the thin lit lines where rocks meet
the ground (receiver bias) gone, no acne on hill_slope's slopes.

Cost (`rsf-game --gpu-timings`: wgpu timestamps per render span; spawn_square / hill_slope, fov
90, RTX 4070 Ti S): sampling (`rrp_deferred_lighting` 0.13–0.24 ms vs 0.03–0.05 without) ~0.1–0.2
ms; casters (`per_view_shadow_pass`) 0.6–1.3 ms, ~0.1–0.3 ms over bevy's own cascades; GPU
preprocessing (`uniform_allocation` + `bin_unpacking`) 1.4–3.5 ms, +0.4–1 ms. The GPU total is
~4–5 ms of a 8–16 ms frame: the frame is CPU-bound, and a `bevy/trace_chrome` build shows the
shadow cost in bevy's render world per view x instance (shadow instance buffers, preprocess bind
groups, command submission). Interleaved, 4 rounds, p50 HEAD 90ef574 -> now: spawn_square
16.5/16.7/19.9/20.6 -> 13.0/13.2/15.2/15.7 ms (no sun shadow 11.0/14.4/13.1/13.2), hill_slope
16.4/8.4/11.1/11.1 -> 8.3/7.6/9.3/11.2 ms (7.3/8.2/8.6/11.6); the machine was shared, so rounds
swing ±30 %. Removing the per-frame `CascadesFrusta` override and the caster culling both
landed in this; sampling tricks (half-res, early-outs) have ≤ 0.2 ms to win.

`shader-oracle reference` renders vanilla's shadow (tools/shader-oracle/README.md § Reference
scenes) from the dump's `sun_shadow` cascades and `casts_shadows` draws. Sun visibility (lit with
/ without shadows) on surfaces both sides draw at the same depth, `-- --terrain-forward` vs
`--no-sun-shadows --terrain-forward`: spawn_square mean 0.9924 ours / 0.9928 reference, mean
|Δ| 0.0012, shadowed-pixel IoU 0.74; hill_slope 0.9974 / 0.9984, |Δ| 0.0011, IoU 0.57. Light
accumulation on shared standard surfaces stays ours/ref 0.97 (spawn_square) and 1.00
(hill_slope) with shadows on both sides. Most shadowed pixels are not shared (the reference has
no terrain or Terrain Blend rocks: they neither receive nor cast there), so these numbers cover
prefab-on-prefab shadows only.

## Captured draws

`shader-oracle replay --draw <export>/draws/<eid> [--material <name>] [--ours-inputs
<shot-dir>/passes/<scene>/inputs.json]` (D3D11 captures):

1. **Floor**: the captured DXBC replayed on D3D11 with every captured input and each target
   initialised to its pre-draw bytes, vs the captured post-draw target. Measured on the oracle's
   captured steel_pillars_bld draw: bit-exact on the same adapter (4 float MRTs, 65536 px, max abs
   0); on WARP vs the NVIDIA capture: RT0 max 3.0e-2 (p99 1.1e-2), RT1 1.3e-2, RT2 3.9e-3, RT3 0
   (BC decode differences between adapters).
2. **Inputs**: the variant is identified by byte-exact bytecode match against the install
   (identical programs are shared between shaders, e.g. Rust/Standard and Rust/Standard + Wind:
   pass `--material`/`--shader` to pick); its parameter layout names every captured constant,
   listed beside the oracle's reconstruction (`values::fill`) and rsf-game's `inputs.json` (sun
   `_WorldSpaceLightPos0`/`_LightColor0`, flat ambient as `ambient_SHA*.w`, `TOD_*` sky and fog,
   camera, exposure, clock under `rsf.*`).
3. **Maths** (`--material`): the material's constants replaced by the captured values (Color
   properties de-linearised), then `run::run_material` diffs vanilla's DXBC against our WGSL per
   G-buffer term; each bound texture is checked for byte identity with what the oracle loads.
   On the self-capture all eight material textures were identical texels and the per-term diff
   matched the plain oracle run (≤ 6e-8; normal p99 0).

Our own frame's GPU inputs are also in an rsf-game self-capture: its draw dumps carry Bevy's
view/lights/material uniforms by name.

## Offline shader bytecode (no game process)

The bundles carry the D3D11 programs. `rsf-shader-dump` (rsf-assets) reads them from the client
install (read-only) and writes to `out/` only:

```
cargo run -p rsf-assets --release --bin rsf-shader-dump -- --list "blend layer"
cargo run -p rsf-assets --release --bin rsf-shader-dump -- --extract "Rust/Standard Blend Layer" ^
  --pass 0 --keywords _BASELAYER_ON,DIRECTIONAL --out out/fidelity/dxbc
```

Per variant (keywords must all be present; up to 64 per pass and stage): `<stem>.dxbc`,
`<stem>.txt` (keywords, I/O signatures, chunks), `<stem>.asm` (Windows SDK `fxc /dumpbin`,
found automatically under `Windows Kits\10\bin`), plus `s<sub>p<pass>-<vs|hs|ds|ps>-params.txt`
(hull/domain stages for tessellated shaders such as the ocean): Unity's
constant-buffer layout (`cb0[n]` -> property name). Unity strips DXBC reflection (no RDEF), so
that table is the only name source; variant-specific parameters (`m_ParameterBlobIndices`) are
not decoded yet. Example: the Blend Layer forward PS reads `cb0[257].x/.y/.z` =
`_DetailBlendFactor`, `_DetailBlendFalloff`, `_DetailBlendMaskMapInvert`: the real layer-blend
curve that rsf-game currently approximates.

## Iteration loop

```
tools/fidelity/loop.sh            # cargo fid -> rsf-game one-shot dump -> reference (cached) -> passes
tools/fidelity/loop.sh --watch    # same, with one persistent rsf-game: shader edits need no build
tools/fidelity/loop.sh --stop     # end the watcher
  [--scene spawn_square] [--out out/fidelity/loop] [--target target-rdc] [--sun-scale 3.14159]
  [-- extra rsf-game args, e.g. --no-world --no-grass (terrain only) or --lighting pbr]
```

One screen: per-step milliseconds, the reference's ours/reference luminance per G-buffer class,
and one line per compared pass (`<out>/reference/<scene>/passdiff/report.md`; logs in `<out>`).

- `--watch` runs a copy of rsf-game (`<out>/rsf-game-watch.exe`, so `cargo fid` can relink)
  with `--watch`: `shader_reload` re-reads `crates/rsf-game/assets/shaders/*` on change and Bevy
  recompiles the pipelines (also live in the window); the script triggers a re-render with
  `<shot-dir>/rerun` and waits for `watch.txt`. No `.rs`/`Cargo.toml` newer than the binary: no
  build. A rebuilt binary or other arguments restart the watcher.
- The reference only depends on `drawlist.json` (written in canonical order), `inputs.json`,
  `sky_cube.exr` and the oracle binary, so it re-renders only when their hash changes. Its ours /
  reference ratio lines are then from the last reference run: stale after a shader edit.
- `cargo fid` links with rust-lld (scoped to the alias; a target dir built with another linker
  rebuilds from scratch once, ~9 min at -j4). More jobs do not speed an incremental rebuild.
- Memory: rsf-game and the reference each peak ~1.9 GB commit; with a watcher up, builds and the
  reference failed (`memory allocation ... failed`, E0463) below ~4 GB free commit: `--stop` it
  for Rust work when memory is short. `cargo fid-clippy` / `cargo fid-test` keep the linker.

Measured 2026-10-24 on spawn_square (tier1, PBR unless noted; Ryzen 7800X3D, RTX 4070 Ti S, the
OS file cache nearly empty under memory pressure, so bundle reads were close to cold):

| Step | Before | After |
|---|---|---|
| shader edit → binaries | 5.9 s (`cargo fid` rebuilds rsf-game) | 0 (`--watch`; change check 0.2 s) |
| Rust edit in rsf-game → binaries | 6.5–7.5 s (link.exe 2.6 s) | 4.7–5.0 s (rust-lld 1.2 s) |
| rsf-game `--dump-passes`, one scene | 8.2–8.8 s | same one-shot; watch re-render 2.4 s (1.5 s settle) |
| `shader-oracle reference` | 7.6–8.4 s | 3.8–4.3 s; 0.2–0.5 s when cached |
| `fidelity passes` (PBR / RRP dump) | 19.8 / 29.4 s | 1.8–2.2 / 3.7 s, reports byte-identical |
| `shader-oracle sweep --sample 10` | 4.7 s | 3.1 s |
| shader iteration end to end | ~42 s (PBR), ~51 s (RRP), 4 commands | 5.2–5.5 s (PBR), one command |

Where the time was: `fidelity passes` was ~90 % NCC alignment search (scale scan, coarse shift
search and 2 × 12 tiles × 65² shifts per pass, single-threaded): now rayon-parallel with an
integer-shift fast path and row-hoisted bilinear sampling (`align.rs`), three passes at a time
(0.4 GB peak; all twelve at once: 2.9 s but 1.4 GB). The reference spent 5.2 s
LZ4-decompressing each shader's whole D3D11 blob once per material (now once per shader) and
1.6 s decoding textures serially (now batched in parallel). rsf-game's one-shot: install open
1.4 s, first frame 2.2–2.7 s, everything loaded at its start size 4.1–4.8 s, streaming settled
5.7–6.3 s, then the scene's 5 s `settle_ms` (counted from placement) and the dump. Vulkan
pipelines compile within loading; on DX12 FXC added ~19 s (DXC: none). Defender: ~1 CPU-s per
incremental build (its idle baseline is 0.1 CPU-s/s) and +0.4 s on the first launch of a fresh
exe; `tools/dev-perf-admin.ps1` (elevated) adds exclusions for the repo, its target dirs,
`.cargo`/`.rustup` and the build tools, worth ~0.5 s per Rust iteration and ~10 % CPU on larger
rebuilds.

## Known gaps

- Sky, sun, ambient, auto exposure, grading and the Hable tone curve follow vanilla's data
  (`docs/client/SKY.md`); sun and ambient strength are calibrated, not read. Our auto exposure
  holds the camera's EV offset, so the `exposure` perturbation still shows in `exposure_ev`.
- Weather: rsf-game renders no clouds (VolumeClouds), biome fog or rain; scenes pin clear weather.
- Offline mode (`--map`) has no network entities; use the live mode for real comparisons.
- The vanilla viewmodel is not drawn by rsf-game: keep hands empty or mask it.

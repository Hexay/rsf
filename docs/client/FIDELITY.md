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
| Optional RenderDoc path | `tools/fidelity/rdc/` |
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

Live check (same day): our server with `+rsf.director` (3 scenes) and rsf-game joined with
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

## RenderDoc path (optional)

The user allows a graphics debugger on their own RustClient.exe. **Nothing here disables, evades
or tampers with Easy Anti-Cheat.** If RenderDoc cannot launch or inject into the client (EAC or the
launcher blocks it), stop: window capture plus the offline bytecode path below are the fallback.
The scripts are untested here (RenderDoc was not installed); they follow RenderDoc 1.3x's
documented Python API.

1. Install RenderDoc. In qrenderdoc: File > Launch Application, executable
   `...\steamapps\common\Rust\RustClient.exe`, working directory its folder, capture options
   default. Launch, then join as in the session above (server with `+rsf.director`).
2. Trigger on the director's signals: `qrenderdoc --python tools/fidelity/rdc/trigger.py` with
   `RDC_SIGNALS=out/fidelity/signal.jsonl` and `RDC_OUT=out/fidelity/run1/rdc`. It connects to the
   injected target and calls `TriggerCapture` on each `capture`, copying `<scene>.rdc`.
   (Manual alternative: press RenderDoc's capture key while the director holds a scene.)
3. Export: `qrenderdoc --python tools/fidelity/rdc/export.py` with `RDC_FILE=<scene>.rdc` and
   optionally `RDC_DRAWS=<eid,eid>`. Writes `actions.json` (draw/pass order by marker), every
   render target at the end of each marker pass (`passes/`, PNG or EXR for float targets: albedo,
   normals, lighting, pre-post), and per chosen draw the VS/PS disassembly and constant-buffer
   values (`draws/<eid>/`).
4. Use: compare the pass targets with rsf-game's equivalents (pre-post colour first), and read the
   blend-layer, detail-overlay and foliage `_BaseColor` maths and constants from the draws that
   render those materials.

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

## Known gaps

- Sky, sun, ambient, auto exposure, grading and the Hable tone curve follow vanilla's data
  (`docs/client/SKY.md`); sun and ambient strength are calibrated, not read. Our auto exposure
  holds the camera's EV offset, so the `exposure` perturbation still shows in `exposure_ev`.
- Weather: rsf-game renders no clouds (VolumeClouds), biome fog or rain; scenes pin clear weather.
- Offline mode (`--map`) has no network entities; use the live mode for real comparisons.
- The vanilla viewmodel is not drawn by rsf-game: keep hands empty or mask it.

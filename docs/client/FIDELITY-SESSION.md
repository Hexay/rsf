# Fidelity harness: live capture session

Part of docs/client/FIDELITY.md (index, scene files, metrics). This file: what the server can set
on the real client, the user's capture steps, frame sidecars and FOV handling.

## What the server can set on the client, and what is manual

The client is IL2CPP, so its own console allow-list is not visible. The server decompile shows
the gate (`Facepunch.Console/ConsoleSystem.cs`, server-sent clientside commands are blocked unless
`AllowRunFromServer`), and no `graphics.*` or `effects.*` convar carries that flag.

| Setting | How | Server-settable |
|---|---|---|
| Position | `BasePlayer.Teleport` = MovePosition + ClientRPC `ForcePositionTo(Vector3)` | yes (director) |
| View direction | ClientRPC `ForceViewAnglesTo(Vector3 forward)`: a world forward vector, not Euler angles | yes, yaw and pitch; the director re-asserts it when a client's ticks disagree |
| Time of day | EnvSync (`net_env.prefab`) snapshot `environment.dateTime` (`DateTime.ToBinary`); re-sent every 1 s during a scene, because clients run their own day clock between syncs | yes, needs `+rsf.save` (EnvSync only exists as a restored entity) |
| Weather | `weather.*` replicated convars broadcast as `ConsoleReplicatedVars` (as `ServerMgr.OnReplicatedVarChanged` does) | yes |
| FOV, AA, post effects, HUD, quality | client convars, no `AllowRunFromServer` | **no**: manual checklist |
| Window size / mode | options menu | **no**: manual |

`fidelity settings` reads the client's `cfg/client.cfg` (read-only; default
`C:\Program Files (x86)\Steam\steamapps\common\Rust\cfg\client.cfg`) and writes the checklist.
`graphics.hud` is not a saved convar, so it is always listed. Tier-1 lines: `effects.antialiasing 0`,
`effects.sharpen False`, `graphics.fov 75`, `graphics.hud False`. The same command lists every
rendering convar with its rsf-game equivalent (`--fov`, `--lod-bias`, fixed behaviour, or UNMAPPED).

## The capture session (user steps)

Do not change anything in the client between scenes. Rust and our server run on this machine
only (loopback); the server needs no EAC (`docs/server/REAL-CLIENT-JOIN.md`). For a RenderDoc
session use `tools/fidelity/rdc/vanilla-session.sh` instead (FIDELITY-RENDERDOC.md § RenderDoc path).

1. **Checklist** (once per session):
   `task fidelity -- settings data/fidelity/tier1.toml --out out/fidelity/checklist-tier1.md`.
   In the game's options: windowed (or borderless) with a 1280x720 client area, the aspect ratio
   must be 16:9, since `compare` resamples sizes but cannot fix aspect.
2. **Server with the director** (one run per session: the director plays its scenes once):

   ```
   cargo run -p rsf-server --release -- +rsf.map out/m2/proceduralmap.1000.12345.289.map ^
     +rsf.save out/m2/proceduralmap.1000.12345.289.sav +server.ip 127.0.0.1 +server.port 28015 ^
     +rsf.director data/fidelity/tier1.toml +rsf.auth dev
   ```

   The log shows `director: <n> scenes, signals to out/fidelity/signal.jsonl`.
3. **Window capture**, in a second shell, before joining:
   `task fidelity -- capture data/fidelity/tier1.toml --run out/fidelity/run1`
   (it waits for signals; window title `Rust`, class `UnityWndClass`; `fidelity windows` lists
   titles if it cannot find the window).
4. **Join**: start Rust from Steam, F1, `client.connect 127.0.0.1:28015`. Once in the world, type
   the checklist's F1 lines (`graphics.hud False` at least), close the console, wake up (Space or
   click, if not awake already), then do not touch mouse or keyboard. Keep the window visible and
   not minimized (PrintWindow copes with being covered; minimised windows have no frame; it fails
   on elevated windows, which Rust is not).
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

Frames without sidecars: pass each side's FOV explicitly, e.g. `--reference-fov 90 --ours-fov 90`.

## Frame sidecars, FOV and poses

Every captured PNG has a `<scene>.json` (`tools/fidelity/src/meta.rs`): `fov_v` (vertical, the
configured value; rsf-game's `--perturb fov` is deliberately not recorded, so the self-test still
sees it), `fov_source` (`--fov`, `client.cfg`, `scene file`), size, the client's own pose
(rsf-game), and `server_poses`: what the director saw of each player at the capture signal.

`compare` takes each side's FOV from `--reference-fov`/`--ours-fov`, else the sidecar, else the
scene file, and zooms ours about the centre to the reference's FOV before measuring
(`k = tan(fov_ours/2) / tan(fov_ref/2)`; uncovered borders are masked). Rust's `graphics.fov` is
the **vertical** FOV, like Unity's `Camera.fieldOfView` and Bevy's: matching scenes at 90 on both
sides align with scale 0.995–1.002 (a horizontal 90 would be ~59° vertical at 16:9, a 1.75× scale
error). The pose and view checks that gate compare: FIDELITY.md § Metrics.

Parallax tiles count only with a distinct peak (margin 0.25 over its ±48 px neighbourhood)
strictly inside their search window (the global search range + 48 px); water and sky otherwise
produce boundary peaks that read as 50 px of parallax. The global warp is fitted on the largest
group of tiles that agree (RANSAC over tile shifts, `align_tiles.rs`): a camera offset moves
near grass ten times more than the hill behind it, and a whole-frame fit let high-contrast grass
drag the shift to −80 px and bend the scale.

# Fidelity harness: vanilla RenderDoc session

Part of docs/client/FIDELITY.md. This file: the `rdc` tools, self-capture validation, launching the
real client under RenderDoc and what `vanilla-session.sh` does.

## RenderDoc path

Frame captures localise a divergence per pass, per draw, and inputs vs maths; the tooling is
validated on our own processes (§ Self-capture validation) and runs unchanged on the real client.

Vanilla: `RustClient.exe` directly under RenderDoc, never `Rust.exe` (EAC); the user starts it.
Build (background, own target dir): `CARGO_TARGET_DIR=target-capture cargo build -p rsf-server
--release` and `CARGO_TARGET_DIR=target-capture cargo fid`; then `sh
tools/fidelity/rdc/vanilla-session.sh [--tiers tier1,tier2 | --scenes <toml>] [--port 28015] [--run DIR]` (§ Vanilla session).

### Tools (RenderDoc 1.46, `winget install BaldurKarlsson.RenderDoc`)

| Command | What |
|---|---|
| `fidelity rdc trigger --signals <signal.jsonl> --out <dir> [--connect-timeout s]` | waits for the program under RenderDoc (force-connects, taking over from the UI), `TriggerCapture` on each director `capture`, copies `<scene>.rdc`, exits after `done` once every capture is in (`trigger.log`) |
| `fidelity rdc export <x.rdc> [--draws eid,top:N,instanced:N,consts-instanced:N,consts-blit:N,consts:N,allconsts[:N]] [--targets main\|main+smaller\|all]` | `actions.json`; `passes.json` + `passes/<nnn>-<label>/<slot>.exr` (every target at the end of each pass; main-resolution, `main+smaller` adds the smaller ones (bloom/SSAO pyramid), `all` every one); `present`; `draws/<eid>/`; constants-only `consts/<eid>/` (`rdc_consts.py`): `consts:N` = first draw of each distinct VS/PS pair, `consts-instanced:N` = the N most-instanced draws, `consts-blit:N` = every fullscreen draw of the frame's tail (post, SSAO, each bloom level), `allconsts` FIDELITY.md § Draw matching |
| `shader-oracle runtime --export <dir>[,<dir>…] --out <md> --json <json>` | identifies every `draws/` and `consts/` dump in one pass over the install and summarises the uploaded runtime values (tools/shader-oracle/README.md) |
| `rsf-game --fidelity … --signals` | offline rsf-game writes the signal file itself, so trigger.py and `fidelity capture` work without a server |
| `renderdoccmd capture -w -d <repo> <exe> <args>` | launches a program under RenderDoc (env inherited: `WGPU_BACKEND=dx12` for rsf-game) |

Both `rdc` commands run `tools/fidelity/rdc/*.py` inside `qrenderdoc --python` (the only place the
Windows build ships the `renderdoc` module; Python 3.8, no `__file__`/argv, stdout discarded):
inputs travel in `RDC_*` variables, logs go to files, scripts end with `os._exit`. A pass is a run
of consecutive draws with the same marker path and output targets (multi-draw parents such as
`ExecuteIndirect` are not regions). A draw dump (`rdc_draw.py`) holds VS/PS bytecode and
disassembly, every bound constant buffer's bytes, every bound texture subresource in its own
format, samplers, vertex/index buffers with the input layout, fixed-function state, and each
target before and after the draw (raw + EXR).

### Self-capture validation

`tools/fidelity/rdc/selfcapture.sh <target>/iter`: rsf-game offline (DX12, `--signals
--dump-passes`, `out/fidelity/rdc-self/`) → capture → export (`--draws top:3`) → `fidelity passes`
of the capture against the same run's dump (with the Windows SDK's DXC when present: FXC made an
offline DX12 run 27 s vs 7.5 s). Expected: pre-post HDR ratio 1.000, SSIM ≥ 0.996 (grass wind),
depth p95 relative error ~3e-4, presented frame vs PNG SSIM 1.000; draw dumps carry named cbuffers
(wgpu keeps reflection). D3D11: `ORACLE_RDOC=1 renderdoccmd capture … shader-oracle run --material
steel_pillars_bld` captures the oracle's reference draw (FIDELITY.md § Captured draws). Not yet seen on a real
client: the loose (resources.assets) RRP shader matches and tiny-texture texels on D3D11.

Gotchas: captures of rsf-game run 1–3 GB (delete `rdc-self/rdc/*.rdc` after exporting); offline
frames wait for Bevy's pipeline compilation (`fidelity_mode/pipelines.rs`),
which is slow under RenderDoc (~40 s); running it while the real client is open runs out of
GPU/commit memory; RenderDoc's first-run analytics/tips dialogs block `qrenderdoc --python` until
`%APPDATA%\qrenderdoc\UI.config` has them answered.

## Vanilla client under RenderDoc

Facepunch documents running the client without Easy Anti-Cheat: start `RustClient.exe` directly
instead of the `Rust.exe` EAC wrapper (support article "Launching Rust with EAC disabled
(RustClient.exe)", <https://support.facepunchstudios.com/hc/en-us/articles/15041503601437>). That
client joins only non-EAC servers, which rsf-server is (encryption 0, loopback), so RenderDoc >
Launch Application on `RustClient.exe` is the supported path. Never capture through `Rust.exe`
(child-process hooking injects into the EAC-protected client) and never inject into or patch an
EAC process. The user starts the client; scripts never do.

| RenderDoc > File > Launch Application | Value |
|---|---|
| Executable Path | `C:\Program Files (x86)\Steam\steamapps\common\Rust\RustClient.exe` |
| Working Directory | `C:\Program Files (x86)\Steam\steamapps\common\Rust` |
| Command-line Arguments | `-logfile output_log.txt -timestamps -disable-gpu-skinning -rrp.enabled 1` + the first tier's preset as `+convar value` (`fidelity client-args <scenes>`; the session prints the full line) + `+graphics.hud False` |

The first arguments are what Steam's launch options (appinfo 252490) hand `Rust.exe`; without
`-rrp.enabled 1` the client may skip the RRP path (the session checks `rrp.enabled: "True"` in
`output_log.txt`). `+` convars are saved into `client.cfg` on quit; the session restores the
user's copy afterwards (`<run>/client.cfg.before`, the session's in `client.cfg.session`).
Facepunch's `CommandLine` (Facepunch.System) starts a new switch at any token beginning with
`-`/`+`, so `+graphics.dlss -1` would run `graphics.dlss 1`: such values go in the F1 console
instead (`client-args` prints them after the first line). [unverified: that `+` arguments apply after `client.cfg` loads; the
summary lists any AA/sharpen pass found.] Join with F1 `connect 127.0.0.1:<port>`. Client 26140533
logs `Protocol: 2635.289.1` (changeset 168909, same release as 26139947); rsf-server checks the
protocol, not the changeset: use the 26139947 world (`out/m2-26139947/…map/.sav`).

## Vanilla session (one command)

`sh tools/fidelity/rdc/vanilla-session.sh [--tiers tier1,tier2 | --scenes FILE] [--port 28015] [--run DIR]`
(build first: § RenderDoc path).

`--tiers` (default `tier1`) = `data/fidelity/<tier>.toml` each; with several, outputs go to
`<run>/<tier>/`, one alone (or `--scenes`) to `<run>/`. It checks binaries, port, disk and memory;
builds the launch line from the first tier's preset (`fidelity client-args`); writes each tier's
`scenes.toml` (26139947 map, the run's shared `signal.jsonl`, `hold_ms` 20000 since a capture
freezes the client for seconds, `fov` = client.cfg's `graphics.fov`); starts rsf-server with the
director (`<run>/director.toml`) and `fidelity rdc trigger`; prints the user steps and follows the
join and the director. Each further tier runs on the same client: a new trigger connects, the
script prints the F1 lines that switch presets (`client-args <next> --from <prev>`; tier1 → tier2
= `effects.ao/bloom/shafts/sharpen/vignet True`) and waits `--switch-s` (120 s; Enter starts at
once), then swaps `director.toml` and touches `signal.jsonl.rerun` (director re-run, no
reconnect). After the last `done` it stops the server, waits for the user to quit Rust (RustClient
takes ~15 GB: ours never runs beside it) and restores `client.cfg`. Then per tier
(`session-process.sh`): renders ours (`rsf-game --connect … --dump-passes --fov`, server
restarted); exports each capture with `--draws
top:3,instanced:3,consts-instanced:24,consts:400,consts-blit:256 --targets main+smaller` (a full
draw dump is ~0.3 GB) and deletes the `.rdc` (`--keep-rdc` keeps it); runs `shader-oracle
runtime` over all exports, sets `passes.toml` `[depth]` from the captured `_ProjectionParams`,
runs `fidelity passes` and the foliage `scan` per scene; writes `SUMMARY.md` (with the post
shaders identified). `--skip-vanilla`/`--skip-ours` with `--run` re-process a run; `--stand-in`
(one tier) puts rsf-game under `renderdoccmd` in the client's place (dry run); `--replay`:
FIDELITY.md § Capture replay; `--dump-state`: docs/client/STATE-DUMP.md.

Tier 1 + tier 2 in one RustClient launch: `--tiers tier1,tier2`; launch RustClient from RenderDoc
with the printed arguments, F1 `connect 127.0.0.1:28015`, any printed F1 lines, close F1, Space,
hands off; after tier 1's five captures, F1, the five printed `effects.* True` lines, close F1
(Enter in the script terminal, or wait 120 s); after tier 2, quit Rust.

`SUMMARY.md`: client build, protocol, `rrp.enabled`, a note on RustClient's bootstrap line
"[EAC] Loading EasyAntiCheat" (logged in the non-EAC mode too), capture sizes, AA/sharpen passes;
per-pass diffs; foliage `_BaseColor` by name and as raw `cb0[299]` (the ground_plants draw's
`cb0[299].yzw` is the value to report); then `runtime`'s categories (camera planes, exposure,
sun, ambient, terrain splat colours, TOD sky, clouds, ocean). `runtime.json` has every named
constant of every identified draw. Per draw: `shader-oracle replay --draw
<run>/export/<scene>/draws/<eid> --ours-inputs <run>/ours/passes/<scene>/inputs.json [--material <name>]`.

Before launching: pause other rsf-game sessions (bench, `loop.sh --watch`) and cargo builds;
free commit should be well above 20 GB (the preflight prints it).

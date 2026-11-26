# Fidelity harness: vanilla RenderDoc session

Part of docs/client/FIDELITY.md (§ RenderDoc path has the build line, the `rdc` tools and
self-capture validation). This file: launching the real client under RenderDoc and what
`vanilla-session.sh` does.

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
| Command-line Arguments | `-logfile output_log.txt -timestamps -disable-gpu-skinning -rrp.enabled 1 +effects.antialiasing 0 +effects.sharpen False +graphics.hud False` |

The first arguments are what Steam's launch options (appinfo 252490) hand `Rust.exe`; without
`-rrp.enabled 1` the client may skip the RRP path (the session checks `rrp.enabled: "True"` in
`output_log.txt`). The `+` convars are tier 1; antialiasing and sharpen are saved, so they stay in
`client.cfg` afterwards. [unverified: that `+` arguments apply after `client.cfg` loads; the
summary lists any AA/sharpen pass found.] Join with F1 `connect 127.0.0.1:<port>`. Client 26140533
logs `Protocol: 2635.289.1` (changeset 168909, same release as 26139947); rsf-server checks the
protocol, not the changeset: use the 26139947 world (`out/m2-26139947/…map/.sav`).

## Vanilla session (one command)

`sh tools/fidelity/rdc/vanilla-session.sh [--port 28015] [--scenes data/fidelity/tier1.toml] [--run DIR]`
(build first: FIDELITY.md § RenderDoc path).

It checks binaries, port, disk and memory; writes `<run>/scenes.toml` (26139947 map, own signal
file, `hold_ms` 20000 since a capture freezes the client for seconds, `fov` = client.cfg's
`graphics.fov`); starts rsf-server with the director and `fidelity rdc trigger`; prints the user
steps and follows the join and the director. After `done` it waits for the captures, stops the
server, waits for the user to quit Rust (RustClient takes ~15 GB: ours never runs beside it);
renders ours (`rsf-game --connect … --dump-passes --fov`, server restarted); exports each capture
with `--draws top:3,instanced:3,consts-instanced:24,consts:400` (a full draw dump is ~0.3 GB) and
deletes the `.rdc` (`--keep-rdc` keeps it); runs `shader-oracle runtime` over all exports, sets
`passes.toml` `[depth]` from the captured `_ProjectionParams`, runs `fidelity passes` and the
foliage `scan` per scene; writes `<run>/SUMMARY.md`. `--skip-vanilla`/`--skip-ours` with `--run`
re-process a run; `--stand-in` puts rsf-game under `renderdoccmd` in the client's place (dry run);
`--replay`: FIDELITY.md § Capture replay; `--dump-state`: docs/client/STATE-DUMP.md.

`SUMMARY.md`: client build, protocol, `rrp.enabled`, a note on RustClient's bootstrap line
"[EAC] Loading EasyAntiCheat" (logged in the non-EAC mode too), capture sizes, AA/sharpen passes;
per-pass diffs; foliage `_BaseColor` by name and as raw `cb0[299]` (the ground_plants draw's
`cb0[299].yzw` is the value to report); then `runtime`'s categories (camera planes, exposure,
sun, ambient, terrain splat colours, TOD sky, clouds, ocean). `runtime.json` has every named
constant of every identified draw. Per draw: `shader-oracle replay --draw
<run>/export/<scene>/draws/<eid> --ours-inputs <run>/ours/passes/<scene>/inputs.json [--material <name>]`.

Before launching: pause other rsf-game sessions (bench, `loop.sh --watch`) and cargo builds;
free commit should be well above 20 GB (the preflight prints it).

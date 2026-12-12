# Wasm spike — wasmtime mods inside RustDedicated

> Archived 2026-11-24: the Harmony-bridge track stopped 2026-10-17; a measured record only.
> Code (crates/rsf-host, bridge/, mods/, wit/) deleted 2026-12-10; it lives at tag `archive/harmony-mvp`.

Question: can the Rust host run component-model mods (wasmtime 49, `wit/rsf-mod.wit`) inside the
server process, at what cost per hook, and are traps and runaway mods contained?

Ran (task deleted; git history): `task spike`. Code: `crates/rsf-host/src/mods/`, `bridge/src/WasmSpike.cs`, test mod
`mods/hello`. In-process tests without the server: `task test` (`crates/rsf-host/tests/mods.rs`).

## Result — 2026-10-17, build 25675327, one mod loaded, one run

Measured in `OnLoaded` during boot (other threads busy), so order-of-magnitude. Raw:
`out/spike-results.json`.

| Check | Result |
|---|---|
| wasmtime in Mono's process (trap handlers, epoch thread) | works; no conflict with Mono/Unity crash handling observed |
| First mod load (engine + linker + compile + instantiate) | 29 ms |
| `on-entity-take-damage` round trip C# → host → wasm → result | 0.53 µs |
| `on-player-connected` (string in, 2 commands out, drain + UTF-8 decode in C#) | 1.8 µs |
| Semantics | environmental damage cancelled; PvP scale 0.5 (two mods multiply to 0.25 in tests) |
| Mod panic (`boom`) | trap → mod faulted, reason `unreachable`, server and host fine |
| Runaway loop (`spin`) | interrupted by epoch deadline after 14 ms (budget 10 ticks × 1 ms), mod faulted |
| Reload (shutdown + load) | 14 ms, healthy after |

## Consequences

- ~0.5 µs per hook per mod is fine for event hooks (10k damage events/s ≈ 0.5% of a core) and
  wrong for per-entity-per-tick work — confirms the design rule: wasm gets coarse events; hot
  per-entity paths are first-party native code in the host.
- A trapped component instance can't be re-entered, so faulting the mod and requiring a reload is
  the right model, not retrying.
- Reloading a *mod* is cheap (14 ms). Reloading the *host DLL* after wasmtime has initialised is
  unverified and likely unsafe: wasmtime installs process-global trap handling that would point
  into an unloaded module. Plan: hot-reload mods, restart the server for host upgrades.

## Not covered

- Per-call cost breakdown (mutex, epoch reset, lowering, guest work) — profile before optimising.
- Many mods, real hook wiring (Harmony patches on `BasePlayer`/`BaseCombatEntity`), live-tick timing.
- Compile cache (`Engine::precompile_component`) to cut load time; Linux.

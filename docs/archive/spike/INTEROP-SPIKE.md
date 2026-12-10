# Interop spike — Rust host inside RustDedicated

> Archived 2026-11-24: the Harmony-bridge track stopped 2026-10-17; a measured record only.
> Code (crates/rsf-host, bridge/, mods/, wit/) deleted 2026-12-10; it lives at tag `archive/harmony-mvp`.

Question: can the vanilla server's Mono load a Rust cdylib from a Harmony mod, at what per-call cost,
and do panic containment and shadow-copy hot reload work in-process?

Ran (runner and task deleted; git history): `task spike` (`tools/spike-run.ps1`). Code: `bridge/src/InteropSpike.cs`, `crates/rsf-host/src/spike.rs`.

## Result — 2026-10-17, build 25675327, Windows 11, one run

Measured in `OnLoaded` at `BeforeSceneLoad`, while the server is still booting — other threads are
loading assets, so treat timings as order-of-magnitude. Raw: `out/spike-results.json`.

| Check | Result |
|---|---|
| Runtime | Mono 6.13.0, 64-bit |
| Loader interface | `IHarmonyModHooks { OnLoaded; OnUnloaded }` in `Rust.Harmony.dll` — verified by decompiling the staging build |
| Cecil rewrite of an assembly using `delegate* unmanaged[Cdecl]` | works |
| Managed static call (no-inline baseline) | 2.4 ns |
| Native call: function pointer / delegate / DllImport | 6.6 / 6.8 / 6.6 ns — ~4 ns transition, styles equivalent |
| Batch: sum 10k 24-byte structs, one call | native 6.4 µs vs managed loop 27.3 µs (Mono's JIT ~4× slower on a trivial loop) |
| Panic inside `guard` | contained, returns -1, host keeps working; panic message lands in the server log |
| Shadow copy load (`LoadLibraryW`) | 26 ms |
| Two shadow copies | independent statics; `FreeLibrary` succeeds; the other copy survives; files deletable after free |

## Consequences for the bridge design

- Per-call overhead is ~4 ns, not the 20–100 ns the web research quoted (06). Per-event calls are
  affordable; batching still wins for per-entity work because Mono's JIT is the slower side.
- Use function pointers resolved from shadow copies: same speed as DllImport, and unloadable.
- The native file must not sit directly in `HarmonyMods/` — HarmonyLoader feeds every `*.dll` there
  to Cecil as a managed assembly. It lives in `HarmonyMods/rsf/`.
- HarmonyLoader renames each mod assembly with a GUID suffix and loads it from bytes, so
  `Assembly.Location` is empty; resolve paths from the working directory (the server root).

## Not covered

- Linux (`dlopen` path is written, untested). Steady-state timings during a live tick.
- Mono thread attachment for callbacks from Rust threads (design avoids them: queue + main-thread drain).
- wasmtime inside the host (next spike).

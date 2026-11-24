# Direction (rewritten 2026-11-24; the 2026-10-17 synthesis is in git history)

## Goal

A from-scratch server for Facepunch's Rust, in Rust, at gameplay and byte parity with vanilla:
private, non-EAC, direct-connect servers first, then approach Facepunch to make it official.

## Tracks

- **Track C, the server** (`crates/rsf-server`): every vanilla server system ported from the decompile,
  each fn tagged `/// port: Type.Method`, proven by vectors and by regress replays of vanilla sessions.
- **Track B, the headless client** (`crates/rsf-client`): the server's test and load harness (bot swarms,
  botfarm); joins only 127.0.0.1.
- **Track A, the Harmony bridge, is stopped** (2026-10-17): plugin code isn't the bottleneck, and the wins
  profiling found are algorithmic, which C# Harmony does as well. Harmony stays as the capture oracle
  against vanilla (tap, truth); the WIT/wasmtime mod host moves into the plugin system.

## Standing decisions

- Parity everywhere; vanilla's decompile is the oracle, read from `out/decomp/`, never copied.
- Ship no Facepunch code or data: read the player's install at runtime.
- Vanilla's checks (distance, cooldown, line of sight, ownership, rate limits, AntiHack) are ported and
  enforced, never log-only. World and persistence use vanilla's `.sav` format (M2–M5 decisions,
  2026-10-18/24; those milestone docs are in git history).
- Plugins: Oxide drop-in (docs/server/PLUGINS.md), hooks with Oxide names and semantics.
- Native code links in-process; P/Invoke measured ~4 ns over a managed call, so a native boundary
  is per-tick snapshot in, command buffer out, with `catch_unwind` on every export.
- Per-build pipeline (decomp, protoschema, truth) precedes everything: protocol, prefab ids and item
  defs change monthly.

## Where things are

- Port plan and system order: porting-plan.md.
- How agents work: docs/net/FIX-AGENT-BRIEF.md, docs/WORKFLOWS.md.
- Milestone 1 scope: docs/design/M1.md.

# Port harness handover (harness1, 2026-11-19)

Design: research/port-harness-design.md (§6 = user decisions, settled). Branch `fix-harness`.
Capture side (step 2): research/harness-capture-handover.md (branch fix-harness-capture, merged here).

## State

Step 1 done, pilot partly run. `tests/vectors.rs` green: pass 2, fail 0, skip 33; two shuffled
runs (`RSF_VECTORS_SHUFFLE=7`) agree; bench boot ~0.9 s, vectors ms.

| fn | result | blocker |
|---|---|---|
| CCTV_RC.SetLookingAtPoint | 2/2 pass (full disk-save compare) | — |
| BaseCombatEntity.DoRepair | 15 skip | awake player node (see 1) |
| CodeLock.TryUnlock | 3 skip | awake player node (see 1) |
| MiningQuarry.EngineSwitch | 5 skip | pre `canExtractLiquid` has no Field reader (see 2) |
| AutoTurret.IdleTick | 10 skip | no invoker: both ports take `&mut Brain`/`&mut Turret` (see 3) |

No real parity bug found yet. Harness bugs found and fixed: clock must be set before loading pre
saves (saved `x - Time.time` fields); pre saves must load as live snapshots (`SpawnPins.live_save`,
else CCTV zoom clamps as a file load does); restore must ignore despawn-command errors of children.

## What's where

- `rsf_vectors::proto` (moved statediff tree + ulps; replay re-exports), `save` (leaf compare, ≤6
  leaves listed), `run` (`load_dir`, `run_all`, outcomes), `check` (saves, kills, `Port::schema`).
- `persist::load::spawn_records` + `entity::saved::spawn_record`.
- `crates/rsf-server/src/vector/`: `mod.rs` Bench/ServerPort/Invoker, `arg.rs` decoding (RPC
  `{player, read}` arg: a `player` Entity param binds its sender), `scope.rs` build/call/observe/
  restore, `fields.rs` setters (`_health`, `_maxHealth` reader, `flags`), convars via
  `conn::convars::get_or_set`. CCTV fields in `deployable/electric/cctv_aim.rs`.
- rsf-port `invoker.rs`: auto invokers; `#[hit(vector = skip("why") | path::f)]`.
- Run: `tools/locked.sh build cargo test -j 4 --profile sim -p rsf-server --test vectors --no-run`,
  then the binary with `LD_LIBRARY_PATH=<build dir>/sim/build/steamworks-sys-*/out` (fixgate does
  this; `cargo test` alone exits 127). `RSF_VECTORS=<substr>`, `RSF_VECTORS_SHUFFLE=<seed>`.
- Re-extract after a capture: `target/debug/vectors out/vectors/server-<x>/probe.jsonl --out
  data/vectors/server/<x> --cap 24 --per-shape 2` (rsf-vectors bin, save-aware).

## Next

1. Awake players: `spawn_records` makes every player record a sleeper (`sleeper::spawn`); vanilla's
   pre player is awake (no Sleeping flag, no `currentLife`). Load it awake (no StartSleeping, no new
   life story) when the record isn't sleeping, then drop the skip in `scope::build_nodes`. Unblocks
   DoRepair and TryUnlock.
2. Generated `state` lists are loose (capture handover): fields like `canExtractLiquid`,
   `HopperMountType`, `clientLastAttackedTime`, BuildingBlock `_maxHealth` (vanilla 0) need a reader
   (prefab constants), or a per-probe `ignore` key read by the harness. Consider: a pre field the
   save covers (or client-only) should not be required — decide with the capture agent.
3. IdleTick: hand invoker (`#[hit(vector = path)]`) building `Brain`/`Turret` from the entity.
4. Callees: vectors with `calls` skip ("callees not traced yet"); hook `check::Trace` into
   `probe::open`.
5. Then pilot exit check, `task vectors` timing (< 15 s after build), and step 4 (decisions 1, 2:
   pick K from pilot data).
6. Docs: PROBES.md § Vectors paragraph for the server harness once DoRepair/TryUnlock run.

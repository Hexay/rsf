# Electricity handover (fix-io9)

Branch `fix-io9` (worktree `/srv/agents/work/rf-io6`), from fix-io8 + master. Every port carries
`/// port:`; IO ports are checked by `cargo test -p rsf-io --test vectors` (dirs `data/vectors`,
`io-queues`, `io-logic`, `io-devices`, `io-kinetic`, `io-climate`, `io-biofuel`, `io-powergrid`;
`RSF_IO_VECTORS=<absolute dir>` runs one — a relative path silently runs none). Earlier work: git
history of this file. Docs: docs/server/DEPLOYABLES.md § IO graph (Biofuel, Powergrid bullets).

## Done (fix-io9)

1. **BiofuelGenerator** (census #31–35): rsf-io `biofuel` / `biofuel_items` / `biofuel_process`,
   server `io/biofuel.rs` (inventory mirror, sync vars, stir mount link), `RPC_Stir`
   (`deployable/electric/biofuel.rs`), PlayerOpenLoot's UpdateProcessingProgress. Vectors
   `data/vectors/io-biofuel` 89/89. World check (`data/scenarios/io-biofuel.txt`, vanilla
   `out/vectors/io-biofuel`): sync vars, flags, item amounts, fuel equal det-end.sav.
2. **PowergridManager** (census #7), written and gated, **not yet checked against vanilla**:
   rsf-io `powergrid` (stage, powerline energy, decay scales, full-decay pick), server `io/grid.rs`
   (manager, fuse registry, ServerTick, stage queue, `conv.powergrid`, powerline energy) and
   `io/grid_decay.rs`; generators take a save's `electricGenerator.requiredPowergridStage`
   (`io/powergrid.rs seed_generator`; without it the grid unpowered a monument press button).
   Truth dumper `powergridstages.json` (tools/truth `PowergridDump.Stages`); vector port
   `vector::powergrid`; probes `data/vector-probes/io-powergrid.toml`; scenario
   `data/scenarios/io-powergrid.txt`; the tap's `rsf.give` now reaches a fuse box.

## Open (next)

- **Powergrid capture** (memory was full all session): clone the install
  (`cp -a --reflink=always /srv/agents/work/rust-builds/26139947 …-io10`), then
  1. `SERVER_DIR=<clone> DEST=out/truth-stage/io10/powergridstages RSF_TRUTH_ONLY=powergridstages
     tools/locked.sh vanilla tools/truth-run.sh` → stage, report for install;
  2. `SYSTEM=io-powergrid FRAMES=1600 OUT=out/vectors/io-powergrid VEC_OUT=data/vectors/io-powergrid
     SERVER_DIR=<clone> TAP_BIN=… PORT=… tools/locked.sh vanilla sh tools/vectors-run.sh`;
  3. vectors, then the world check (ours with `+rsf.truth` pointing at a staged copy holding
     powergridstages.json; statediff the box, `ap`, `la` and the manager — id = prefab 2475379399).
  Unverified guesses to check there: a fuse box's capacity = `LootInventory.capacity`, the
  ServerTick/RunList frame order (stage at LateUpdate, entities at the next Update), whether
  lockstep's restored invoke list holds the manager's two invokes (`own_ticks` otherwise).
  Not ported: a broken fuse's `Item.Drop`, WaterCatcher/Recycler/RentableShop stage reactions,
  powerline access point spawns on a fresh world.
- Biofuel: the half-cooked item's `cookTimeLeft` (last ProcessFood elapsed: 1.125 vs 1.34375), item
  uids, given food's spoil timer (clocks/spoil.rs follows recorded jobs only),
  `rpc_timer_forgiveness` (default 1), `HasStirFloor`'s ignore entity.
- CCTV `ServerTick` (#16–17, #19), Splash, Weather, WaterCatcher leftovers: as in fix-io8's list
  (git show fix-io8:research/io-handover.md).

## Install at merge

- fix-io8's `out/truth-stage/io9/weather/weather.json` → `out/truth/26139947/weather.json`.
- `powergridstages.json` (once captured, above) → `out/truth/26139947/`. Until then the grid
  stays at stage 0 (vanilla's m2 saves are at stage 0 too: the manager has no `On`).
- New vanilla captures: `out/vectors/io-biofuel` (vectors + world-check reference). The
  `26139947-io9` install clone is deleted.

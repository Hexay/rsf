# Electricity handover (fix-io10)

Branch `fix-io10` (worktree `/srv/agents/work/rf-io6`), from fix-io9 + master. Every port carries
`/// port:`; IO ports are checked by `cargo test -p rsf-io --test vectors` (dirs `data/vectors`,
`io-queues`, `io-logic`, `io-devices`, `io-kinetic`, `io-climate`, `io-biofuel`, `io-powergrid`;
`RSF_IO_VECTORS=<absolute dir>` runs one — a relative path silently runs none). Earlier work: git
history of this file. Docs: docs/server/DEPLOYABLES.md § IO graph (Biofuel, Powergrid bullets).

## Done (fix-io10)

1. **PowergridManager against vanilla**: truth `powergridstages.json` (stages 1/4/10/18 fuses;
   now also RecyclerConfig's per-type `requiredPowergridStageToUse`: red = 4) and
   `powerlinespawns.json` (m2 world: 4 spawns). Vectors `data/vectors/io-powergrid` 12/12 (the
   port's stage parse took only the expanded key). World checks (ours: `+rsf.lockstep 0.03125
   +rsf.detfill/detids <vanilla dir> +rsf.scenario … +rsf.persist <f>`, then `replay statediff
   <det-end.sav> <f> --show <id>`): `io-powergrid` (vanilla `out/vectors/io-powergrid-w`) and
   `io-powergrid2` (`out/vectors/io-powergrid2`: burnt fuse, stages 4/3/4, the m2 recycler 1168).
   Fixed: the decay tick is now lockstep's jittered invoke (`determinism::start` TABLE; ours
   ran it unjittered: one frame of decay short), the stage queue runs after
   `IOEntity.ProcessQueue`. Ported: burnt fuse `Item.Drop`, WaterCatcher / Recycler /
   RentableShop stage reactions (`io/grid_queue.rs`), `PowergridManager.Save` (`fuseItemIds`),
   fresh-world manager + powerline access points (`io/grid_spawn.rs`). Left: the second fuse's
   item uid (below) and the access point's `decayEntity`.
2. **Biofuel cookTimeLeft**: no code change; the old capture lacked `det-invokes.txt`, so the
   ProcessFood jitter draws weren't keyed. Re-captured `out/vectors/io-biofuel-w` (RANDLOG +
   INVOKES): `cookTimeLeft`, sync vars, flags equal.

## Open (next)

- Gotcha: `+rsf.persist <f>` loads `<f>` when it exists — delete it before each world-check run
  or ours boots from its last end state (net ids shift by thousands).
- Item uids: the second given fuse 4811 vs ours 4810, biofuel items 4828 vs 4821 (one uid take
  vanilla makes and ours doesn't, before the scenario's give).
- A spawned non-construction DecayEntity (the scenario's static access point) lacks
  `decayEntity {}` in ours' save/snapshot (only `building::unplanned` deployables get `Decay`).
- Food spoil under lockstep: vanilla's FoodSpoilingWorkQueue reaches every food item every frame
  in these worlds (dataFloat = 172800 − (last job − first job); first job the give frame, last
  the frame before the end save: bf1 corn 499 frames, bf2 apple 1543). Ours spoils only on
  recorded clock jobs. Port: when the pins hold no spoil jobs, a job per food item per frame with
  `TimeSince` per uid; mind the biofuel node writing its item copies back over LootInventory.
- Not live-checked: catchers and rentable shops on the grid (m2 has none; needs the bigmap);
  live-deployed recyclers aren't told the stage at spawn.
- Census next (electricity, out/census/26139947.md): CCTV `ServerTick` (#16–17, #19; observable
  via `Locked` while viewed, needs ComputerStation viewing); ItemRestrictedWheelSwitch (water
  treatment GearBox; #39 TickDestroyPassthroughItem, not ported at all: BeginRotate/RotateProgress
  0.1 s invoke, outputtedPower decay, rotateProgress/outputtedPower sync vars); #36–37 Workbench
  and #38/#40 Save methods are other areas or tag-only. ModularCarGarage = vehicles.

## Install at merge

- `out/truth-stage/io10/powergridstages/powergridstages.json` and `powerlinespawns.json` →
  `out/truth/26139947/` (the regress runs used `RSF_REGRESS_TRUTH=out/truth-stage/io10/truth`).
- New vanilla captures: `out/vectors/io-powergrid` (vectors), `io-powergrid-w`, `io-powergrid2`,
  `io-biofuel-w` (world-check references). The `26139947-io10` install clone is deleted.

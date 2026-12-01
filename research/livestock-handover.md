# fix-livestock handover (2026-12-01, devbox2)

State and open items: research/ai/livestock.md § Open. This file: runs and paid-for facts.

## This push
- livestock/restore.rs `build`: Sight clock from `herd_last.sense` (root cause of lamb 34445's splits).
- gather8-mutate-live: `frame_grid = true`. Runs (base = merge of fix-livestock-b, sense = this fix):
  base 32 differ/120 state≠ (PASS); sense, no grid 33 (WORSE); base+grid 32/119;
  sense+grid 31/119, 26 causes, lamb states equal vanilla's through 1047.834.
- queue.rs: stale TODO dropped (live livestock already run from defaultWorkQueue, fix-livestock-b).

## Push 2
- restore.rs: the prefab's own gait speeds (prefab.rs `gait_speeds`, truth gen2.json) and
  AgeGaitPenalty at build. gather8-mutate-live: all 16 lamb states equal vanilla's, 31 differ,
  116 state≠; `--accept` for RequestAnimalStats #32 (ours now sends OnReceivedAnimalStats).
  A/B vs 071540982: out/livestock/ab-gait (only gather8 moves; the lamb's end pose, acquaintance
  and overgrazed area now equal vanilla's).

## Run dirs and tools
- out/livestock/lamb/<tag>/ (run.log, trace/ = shadow state trace); tags base, base2, dbg, sense,
  sense-grid, base-grid. Binaries out/livestock/binV/replay-{base,sense}.
- Credits on ours: `+rsf.trace out/livestock/lamb/trace.toml` (CreditFamiliarity + RefreshHusbandryClocks;
  each live credit records twice: the host copy, then live::apply on the world).
- Vanilla credits: rand.jsonl `herd_familiar` (`other` user, `dt` f32 bits); states `herd_state`;
  start clocks `herd_last.sense` (f64 bits) and `herd_mind`.
- Pose sends per entity: scratchpad possends.py (EntityPosition raw: u64 id at 1, 6×f32 at 9).

## Facts (path:range → fact)
- LivestockAnimal.cs 2059–2097: OnPlayerSensed credits deltaTime×rate within familiarityRadius 20, then TrackTrustedNearby.
- LivestockAnimalFSM.cs 3985–3998: curiousTransition is a tick transition on state_Nothing4, above Rest; 4138–4163
  redirects it to GetUp while off its feet, 4166–4177 to RaiseHead while head down.
- LivestockAnimalFSM.cs 86–136: LanePosition/KeepUpWith (gait from player estimatedSpeed2D, autoBraking).
- LivestockAnimal.cs 3218–3255: CountWalkingAbreast queries brains within 10 m of the player.
- sendcounts.rs:197 vs warp.rs: vanilla window in warped time, records in wall time (see livestock.md § Open).

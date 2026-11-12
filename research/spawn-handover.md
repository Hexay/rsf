# Spawn stream handover (fix-spawn9, 2026-11-12)

Tool: `replay spawndiff <vanilla det-spawns|dir> <ours|dir> [--frames N]` — docs/net/REPLAY.md
§ Spawn stream. Vanilla references (m2 world 1000/12345, normalized boot order, randlog + spawns):
`out/det/sp2` (960 frames, + invokes), `out/det/sp3` (2880 frames). Ours idle run against one:

```
target/sim/rsf-server +rsf.map out/m2-26139947/proceduralmap.1000.12345.289.map \
  +rsf.save out/m2-26139947/proceduralmap.1000.12345.289.sav +server.port 29290 +rsf.auth dev \
  +rsf.cfgdir none +rsf.lockstep 0.03125 +rsf.randlog out/det/<name>/randlog.jsonl \
  +rsf.detfill out/det/<ref> +rsf.detids out/det/<ref>      # SIGINT after the last frame
target/sim/replay spawndiff out/det/<ref> out/det/<name> --frames <N>
```
A longer reference: `OUT=out/det/<ref> FRAMES=<N> RSF_DET_RANDLOG=1 RSF_DET_SPAWNS=<N>
tools/locked.sh vanilla tools/determinism-run.sh` (2880 frames: 160 s wall).

## State

- vs sp2 (960 frames): save records 995/995, kills 55/55, no divergence after boot.
- vs sp3 (2880 frames): first after boot f1919 (ours) / f1921 (vanilla), `SpawnPopulationBase.Fill`
  (SpawnHandler's population tick): mushroom-cluster-5/-6 interleave differently and ours lacks
  123 containers, 43 crate_underwater_basic, 35 metal_detector_source, 37 loot barrels, 10
  vehicle_parts (their loot items too), and has extra junkpiles/collectables; kills 55/57 (f2031
  metal_detector_source ×2).
- Boot: −2 drift from the shopkeeper loadout pick (vanilla's boot RNG is unseeded and unlogged;
  not fixable, the kit is discarded anyway).

## Done in fix-spawn9

- `mapentities.json` installed in out/truth/26139947, tagged `{seed, size, entities}` (the truth
  dumper writes that now); ours spawns it only on that world. The untagged list put the m2 oil
  rigs' sirens into the 2000/2026 regress windows (+1 differ ×3: join snapshots delayed EnterGame).
  Older binaries fail to parse the tagged file and run without map entities, as before.
- NPCDwelling.DestroyShared → CleanupSpawned (`spawn_group::on_destroy` from kill).
- StorageContainer.DoServerDestroy in `entity::kill`: a destroyed container's items are removed and
  their held entities killed (vanilla: Pool.Free → EnterPool → Clear → ItemModEntity.OnRemove).
  social2-poi-s38 +17 state≠ accepted: ours kills a player_corpse (and the backpack it drops) at
  f813 that vanilla keeps, so its held entities stopped leaking — the corpse lifetime is the cause.
- LootSpawn's MoveToContainer removes a fully stacked item (`loot::place`, f160 flashbangs).
- BoatAI.OnTick → EnsureHasFuel (`spawn_group/boat_tick.rs`, f320).
- Lockstep restores RidableHorse records and their saddles (`entity/saved.rs`), like balloons.

## Next

- SpawnHandler population fill at f1921 (sp3): which populations fill in what order, and the
  missing ones (underwater crates, roadside barrels, metal detector sources). Ours fills from
  `entity/spawn.rs:138`; vanilla `SpawnHandler.SpawnTick` → `SpawnPopulationBase.Fill` →
  `ISpawnHandler.TrySpawn`. Then the f2031 metal_detector_source kills.
- Horses' AI motion is not run (randdiff: `RidableHorse.MovementsUpdate`, `UpdateOnTerrain`).
- Bigmap (2000/2026) map entities: needs a truth dump on that world; the loader takes one world.
- randdiff attributes vanilla's unattributed `InvokeHandlerBase`1.DoTick` draws (10006) apart from
  ours' per-invoke keys (`BaseVehicle.AIDriverUpdateLoop` 3 vs 2400): an attribution artifact of
  the census, not a port gap, as far as checked.

## Gotchas

- A live-save replay window must take boot-only ids aside (`children/restored.rs` `boot_only`).
- Spawn-group roots get `children::spawn_for_group`, not `spawn_for`.
- Boat AI, puzzle resets and spawn-group invokes exist only under lockstep (`InvokeHandler`):
  regress replays never run them.
- A truth dir with old-format `vending.json` silently disables NPC vending installs.

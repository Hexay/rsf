# Spawn stream handover (fix-spawn10, 2026-11-12)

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
`RUST_LOG=info,rsf_server::populate=debug` logs each Validate reject (prefab, position, bounds hit).

## State (vs sp3, 2880 frames)

- Takes vanilla 2366 / ours 2336 (fix-spawn9: 1733); save records 995/995; kills 57/56.
- Population tick timing, mushrooms → potato, dive sites, junk piles and their groups (underwater
  crates, loot, barrels, vehicle_parts, scientists by spawn chance) match.
- First after boot: f1923 `halloween-wood-collectable` @141.2,5.6,20.3 — vanilla spawns it, ours'
  BoundsCheck rejects it on the ridablehorse (net 2556, layer 15) standing 1.5 m away. Horse AI is
  not run (vanilla's roams), so its collider sits where the save put it. The rest of that
  population shifts by one take (3 sulfur/1 metal extra, 2 wood/1 bone/1 stone missing).
- f2031 metal_detector_source kills: vanilla 2, ours 0 there and 1 at f2041. Ours' sources sit ~0.4 m
  off vanilla's (95.60 vs 95.99) — likely the halloween shift's knock-on (ids, distribution);
  re-check after the horse.
- Missing by label otherwise: 7 containers, boar/bear (animal populations not run), workcarts.
- Boot: −2 drift from the shopkeeper loadout pick (unseeded vanilla boot RNG; not fixable).

## Done in fix-spawn10

- `populate/tick.rs`: SpawnHandler.SpawnTick — wait `tick_populations`, then one
  AllSpawnPopulations slot per frame end (slot 0 mid-frame), unrun populations still take their frame.
- Population draws go through the unpinned stream with vanilla's site names (`SpawnRng::site`).
- Convar populations take the convar's density (`metaldetectorsource.population` 1200).
- `populate/validate.rs`: SpawnHandler.Validate from truth `spawnchecks.json` (new
  `tools/truth/src/SpawnCheckDump.cs`; installed as a new file in out/truth/26139947). Water level
  reads the map's "water" layer (`TerrainLayers.water`). TODOs in the module doc.
- Population-spawned junk piles / dive sites: `spawn_group::junk::spawned` (StartTimeout,
  CheckEmpty, coroutine groups, KillIfOnSleepingBag draw, JunkPileWater check). DiveSite counts as
  a dwelling. JunkpileNPCSpawner's `UseSpawnChance` (`ai.npc_junkpilespawn_chance` 0.07).
- `metal_detector_source.rs`: ServerInit, SpawnSources/TrySpawnSource/Validate, KillIfNoSources.
- Kill records in det-spawns carry `site` (the Rust caller of `kill`).

## Next

- Horse AI motion (`RidableHorse.MovementsUpdate`, `UpdateOnTerrain`) — now the first spawn
  divergence via BoundsCheck. Then MDS kills, then whatever spawndiff shows next.
- social2-poi-s38 corpse at f785 (player 34185 dies at x=1e30, 2.72 s after join): the bot sends
  a fuzz tick at x=1e30 (tap t=…244.68601) and a normal one 90 µs later (…244.6861). Both pass
  `UpdatePositionFromTick` in both servers (moderator's 2 s `UsedAdminCheat` window after the
  first `ShouldIgnore`). Vanilla takes both in one frame, so the 1e30 point is only a
  TickInterpolator waypoint: FinalizeTick ends at the second tick and its `UpdateEstimatedVelocity`
  currentPos never leaves (704.9,3.8,-681.5). The replay runs one sim frame per arriving tick, so
  ours finalizes at 1e30 and ValidBounds kills (correct for a lone tick). The fix belongs in
  tools/replay frame grouping (same-conn packets µs apart → one frame); it moves every entry, so
  it needs its own branch + full regress. Same cause as the fix-mount FLYING-bit note.
- Bigmap (2000/2026) map entities: `out/truth-s10/mapentities.json` (truth run on that world,
  tagged) is not installed; the loader takes one world — add world selection, then a full regress.
- Validate TODOs: EnvironmentVolumeCheck (no volumes), SpawnableBoundsBlocker, safe zones,
  WaterSystem.Collision ignores, CheckTopologyRadius, TerrainAnchor Radius (none in the data).

## Gotchas

- A live-save replay window must take boot-only ids aside (`children/restored.rs` `boot_only`).
- Spawn-group roots get `children::spawn_for_group`, not `spawn_for`.
- Boat AI, puzzle resets and spawn-group invokes exist only under lockstep (`InvokeHandler`):
  regress replays never run them; `junk::spawned` needs the SpawnGroups resource (absent on 2000/2026).
- A truth dir with old-format `vending.json` silently disables NPC vending installs.
- det-spawns frames: ours' `frame` reads one above vanilla's `f` for the same frame.
- BoundsCheckEx compares the collider's layer *index* with the mask: any odd layer it queries rejects.
- A `ServerInit` that sets `limitNetworking` runs before vanilla's `UpdateNetworkGroup`: insert
  `LimitNetworking` directly, not `set_limit_networking` (that sends subscribers a destroy). It cost
  +2 differ on 8 regress windows whose pins place metal_detector_source mid-window.
- mold "undefined symbol" in `librsf_server` with `CARGO_INCREMENTAL=0`: a bad sccache entry;
  rebuild with `SCCACHE_RECACHE=1` after touching `crates/rsf-server/src/lib.rs`.

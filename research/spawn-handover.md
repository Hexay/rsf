# Spawn stream handover (fix-spawn7, 2026-11-11)

Tool: `replay spawndiff <vanilla det-spawns|dir> <ours|dir> [--frames N]` — docs/net/REPLAY.md
§ Spawn stream. Reference vanilla run: `out/det/sp2` (normalized boot order, FRAMES 960, randlog +
invokes + spawns). Ours idle run against it:

```
target/sim/rsf-server +rsf.map out/m2-26139947/proceduralmap.1000.12345.289.map \
  +rsf.save out/m2-26139947/proceduralmap.1000.12345.289.sav +server.port 29290 +rsf.auth dev \
  +rsf.cfgdir none +rsf.lockstep 0.03125 +rsf.randlog out/det/<name>/randlog.jsonl \
  +rsf.detfill out/det/sp2 +rsf.detids out/det/sp2      # ~60 s wall, then SIGINT
target/sim/replay spawndiff out/det/sp2 out/det/<name> --frames 960
target/sim/replay randdiff out/det/sp2 out/det/<name>/randlog.jsonl --frames 960
```
(`+rsf.truth out/truth-spawn/26139947` was needed until spawngroups.json/mapentities.json were
installed in out/truth.)

## State

- Live ids equal vanilla's from f32 id 3572 to f287.
- First divergence: boot, vanilla id 2569 `item:vehicle.chassis.2mod`
  (`BaseModularVehicle.PreServerLoad`).
- First after boot: f288 `LootFill.DelayFill` items (vanilla 4762…).
- Boot drift: −2 from the shopkeeper loadout pick (vanilla's boot RNG is unseeded and unlogged:
  not fixable, the kit is discarded anyway), −6 from modular-car `GiveUIDs` containers.

## Next items (entry points)

1. **BaseModularVehicle.PreServerLoad / PostServerLoad / ModuleEntityAdded** — chassis item per car
   in InitLoad (vanilla takes `lastUID+1` mid-registration: ids 2569/2585/2611, may collide with
   later records' uids), `ModularVehicleInventory.GiveUIDs` (2 containers per car, ids 3557–3562),
   module items from an unscaled-time invoke (3565–3571). Ours: `vehicle/modular_car.rs` (doc says
   not ported), boot order in `children/restored.rs` (PostServerLoad pass), registration loop in
   `entity/saved.rs`.
2. **LootFill.DelayFill at f288** — vanilla fills loot items in a delayed invoke; ours lacks it.
   `rsre xref 26139947 callers LootFill::DelayFill`; ours' loot fill is `loot/mod.rs`.
3. **f128 kills** — vanilla kills crates (crate_normal ×11, crate_normal_2 ×7, oilrig hackables ×2,
   their markers, dropped weapons) at f128 that ours keeps: likely `PuzzleReset` cleanup
   (`spawn_group/puzzle.rs`) or a despawn sweep. spawndiff's "kills differing" line lists them.
4. **8 horse/saddle save records** only vanilla spawns (ids 2556–2567: ridablehorse,
   horsesaddle(rear)) — ours defers HorseSaddle records (`save: deferred … (parent deferred)` in
   server.log); see `entity/saved.rs` deferred types and `vehicle/horse_inventory.rs`.

## Gotchas

- A live-save replay window must take boot-only ids aside (`children/restored.rs` `boot_only`):
  vanilla made them at its own boot; taking them in-window broke mortar-r12.
- Spawn-group roots get `children::spawn_for_group` (markers + embedded + nested), not
  `spawn_for`: a dwelling's loose templates are its spawn groups', and full `spawn_for` adds
  RHIB/crate extras.
- `mapentities.json` is NOT in out/truth (2026-11-12): installing it moved 128/156 regress entries,
  each +32 state≠ "extra sirenlightorange/alarmsound/oil_rig_radiation" (vanilla's window state
  capture lacks map entities). Fix the state capture/statediff (or skip map entities in windows)
  before installing; spawngroups.json is installed.
- A truth dir with old-format `vending.json` silently disables NPC vending installs.

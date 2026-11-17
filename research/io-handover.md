# Electricity handover (fix-io22)

Branch `fix-io22` (worktree `/srv/agents/work/rf-io6`) = fix-io21 e8248cec + io23 commit 042b182f
+ merge of origin/master 6867e14b (1c658be3; conflict in `display/vending.rs`: master's
CanUseVending hook kept inside the new `player_open_loot`). IO ports: `cargo test -p rsf-io
--test vectors --test prefab`; IO world check: `RSF_IO_WORLD=<vanilla server.log> task io:world`.
Docs: docs/server/DEPLOYABLES.md § IO graph. Earlier work: git history of this file.

## Done (io23)

1. VendingMachine = `Kind::Plain` (PowerConsumption 5): powered → spoil multiplier 0.1.
   ContainerIOEntity.RPC_OpenLoot on a VendingMachine (`display/vending.rs` `rpc_open_loot`,
   admin panel from behind; was "RPC 331989034 has no M1 handler").
2. Spoiled swap (`clocks/spoil_swap.rs`): DeductTimeFromFoodItem crossing 0 → SpoilItem
   (`ItemDefinition.spoil_item`), same amount, GiveItem to the same container, else drop at owner
   + bounds.size.y / Remove; a world item's own food re-drops in place and the entity dies.
   Admin `debug.foodspoilinginventoryhours`. `loot::move_to_with` (defs, borrowed container).
3. WaterPurifier / PoweredWaterPurifier (rsf-io `purifier.rs`, `Liquid.purifier`; host
   `io/purifier.rs`): storage child linked by SpawnedBy / PostServerLoad; ConvertWater,
   powered ConvertWater invoke (5 ± 0.5 s), OnFlagsChanged (storage mirrors R8), PowerDrain;
   campfire Cook through `OvenEnv::fire_mod_cook` + CheckCoolDown (host invoke).
   `Liquid.only_allowed` (onlyAllowedItem) now gates `liquid::accepts` (catchers: water only).

## Repro (vanilla `BOTFARM_REPRO_RUN=repro-io23`, install 26139947-io, port 29315; down)

Up: `repro up --server-dir /srv/agents/work/rust-builds/26139947-io --port 29315 --world bigmap
--probes data/probes-io.toml` (probes now include FoodSpoilingInventoryHours,
DeductTimeFromFoodItem, WaterPurifier/PoweredWaterPurifier.ConvertWater, OnFlagsChanged).

- `data/repro/io-vend.txt`: powered vending, 5 apples stocked from behind, 49 h spoil on the
  bot's 4 apples. 0/27 differ; vending stock (flags 192, refrigeratedSeconds) and the swapped
  inventory equal. Vanilla probe: one setDirty deduction of 176400 s.
- `data/repro/io-purifier.txt`: sea pump hosed into a powered purifier on a generator. 0/33
  differ; vanilla ran ConvertWater 7× (PoweredWaterPurifier) / 4× (WaterPurifier); no purifier or
  storage state diffs. Other diffs: animals/balloon, not IO.

## Open (next)

- Campfire WaterPurifier not live-checked (FireMod slot set on placement? `base/slots.rs`);
  children.json records its storage loose (parent -1), vanilla parents it to the campfire.
- VendingMachine Reserved3 (DroneAccessible, `UpdateDronePrediction` raycasts) not ported:
  vanilla 0x10600 vs ours 0x10400 in an earlier io-vend run.
- NPCVendingMachine (ContainerIOEntity, no slots) still has no IO kind → no ioEntity on its wire.
- LaserDetector (BaseDetector + TraceAll spherecast CanSee; trigger box from the bundle:
  `rsf-assets-scan <install> --prefab …LaserDetector.prefab`), DigitalClock, StorageMonitor,
  TeslaCoil, FogMachine/SnowMachine power, NeonSign, FluidSwitch, IndustrialStorageAdaptor;
  large: IndustrialConveyor, IndustrialCrafter. ElevatorStatic not started.
- AudioVisualisationEntity R8-rising `Client_PlayAudioFrom`; Gearbox clan score.

## Install at merge

- No truth changes.

# Deployables: biofuel generator and powergrid

Index and graph core: DEPLOYABLES.md § IO graph.

## Biofuel

`rsf_io::biofuel` (CanAcceptItem, yields, UpdateProcessingProgress, item callbacks)
+ `biofuel_process` (ProcessFood invoke, OutputProcessedFuel, stir charge, DoRemoves); the node
mirrors the generator's `LootInventory` (`io/biofuel.rs`: written back after each graph call,
player moves polled per frame into `sync_items`), StirCharge/ProcessedFuel are its auto-saved
sync vars. `RPC_Stir` (`deployable/electric/biofuel.rs`) mounts the `BiofuelStirMount` child
(spawned from truth children.json); `rpc_timer_forgiveness` is its default 1. `PlayerOpenLoot`
runs UpdateProcessingProgress (`loot/container_io.rs`). Calories/organic class come from
items.json (`rsf_io::biofuel::food`). Fuel that merges onto the output stack still takes
its `ItemManager.Create` uid (`Biofuel::merged`, taken by the host).

- Vectors `data/vectors/io-biofuel` (scenario `data/scenarios/io-biofuel.txt`).
- World check: both generators' sync vars, flags, item amounts, fuel, `cookTimeLeft`, the given
  food's spoil timer (`clocks/spoil_queue.rs`) and the generators' item uids equal vanilla's
  det-end.sav. Gotcha: the capture needs `RSF_DET_INVOKES` (`out/vectors/io-biofuel-w`): the
  ProcessFood jitter draws need det-invokes.txt to be keyed.

## Powergrid

The restored `powergrid_manager` entity (`io/grid.rs`): fuse boxes (PowergridFuseBox
`LootInventory`s; a rescan when the container count changes) and their heavy fuses in insertion
order (the save's `fuseItemIds` first), ServerTick (stage = `rsf_io::powergrid` over truth
`powergridstages.json`; `CurrentStage` sync var, `On`, `ClientRPC_OnPowergridStageChanged` to
the boxes), `Save`'s `fuseItemIds`. The stage-change queue (`io/grid_queue.rs`) runs in the
next frame after `IOEntity.ProcessQueue`, every grid entity at once by distance to the power
plant: Generator and WaterCatcher with a required stage (a conditional catcher's `Reserved3`),
PowergridIOAccessPoint, Recycler (`CurrentReceivedPowergridStage` sync var, `Reserved11` from
truth powergridstages.json's `recyclers`: red needs 4; also at PostServerLoad),
RentableShopVendingMachine (`Reserved12`). A spawned grid entity is told the stage at once;
a spawned recycler also sets `RecyclerTypeSyncVar` from truth `recyclerType` and refreshes
(`grid_queue::server_init`). `conv.powergrid` and the powerline energy each frame;
fuse decay (`io/grid_decay.rs`): a burnt-out fuse drops at the box's front (`Item.Drop`).
Lockstep: the decay tick from the start invoke list (`determinism::start` TABLE), ServerTick
every frame by `io::grid`. A fresh world (no save) creates the manager and spawns
`powergrid_powerline_io.static` at truth powerlinespawns.json's poses when it is that world's
(`io/grid_spawn.rs`). Convars from `ConsoleVars` (`powergrid.*`).

- Vectors (arithmetic): `vector::powergrid`, probes `data/vector-probes/io-powergrid.toml`,
  scenario `data/scenarios/io-powergrid.txt` (the tap's `rsf.give` reaches a fuse box's private
  inventory).
- World checks (`out/vectors/io-powergrid-w`, `io-powergrid2`, `io-powergrid3`): box, fuses'
  conditions, burnt fuse drop, manager sync var/flags/`fuseItemIds`, access point, light, the m2
  recycler, the second fuse's uid (a loot pager's `ItemModPager` entity), the access point's
  `decayEntity` (every fresh DecayEntity's template has it), and live-spawned recyclers
  (`data/scenarios/io-powergrid3.txt`: red at stage 0 and 4, green) equal vanilla's det-end.sav.
- Not checked live: catchers and rentable shops (the m2 world has none needing the grid).

# Deployable and electrical RPC families

`crates/rsf-server/src/deployable/`: client RPCs on deployables, IO entities and their held
tools that no other module handles. Citations: build 26139947 (`out/decomp/26139947/src/`).

Power flow is ported engine-free in `crates/rsf-io`, checked against vanilla vectors (`task
vectors`, docs/net/PROBES.md § Vectors) and end states (§ World check).

## IO graph (`crates/rsf-server/src/io/`)

- `IoState` holds the graph by net id. A node exists for a class `rsf_io::kind::of_type` ports
  (truth entities.json fields → `rsf_io::prefab`); other IO classes stay flag-only and their
  wires are invisible to the graph.
- Life: `ServerInit` creates the node (+ `Load(fromDisk)`: outputs, generic fields) and runs
  `Init` unless a save loads (then `PostServerLoad` in net id order); a kill runs `Shutdown`.
  After a load `rsf_io::tick::settle` rebuilds the unsaved energies with saved flags kept.
  A fresh instance starts with its prefab's baked flags (truth `flags`). Monument generators
  take their scene instance's powergrid fields from truth `powergrid.json` (`io::powergrid`,
  by position; entities.json has only the prefab's).
- Doors (`io::door`): a door gets a target-only node. DoorManipulator `FindDoor` (1 m Vis,
  nearest), CustomDoorManipulator pairs with its parent door on deploy (lock permission, else
  toast), `DoActionDoorMissing` re-finds through `Io::find_door`.
- Fuse boxes (`io::fuse`): `HasPassthroughItem` from the `LootInventory`, polled per frame
  (`OnItemAddedOrRemoved` in the frame it changes); decay via rsf-io's invoke (lockstep: the
  boot list's), a broken fuse leaves at once (vanilla: at `DoRemoves`).
- Detonators (`deployable/electric/rf.rs`) broadcast on rsf-io's RFManager while pressed.
- Frame: discharge queue + `ProcessQueue` at the end of Inbound's update chain, IO invokes last
  (`LateUpdate`). Every `with_io` call ends by copying node flags onto the entity
  (`OnFlagsChanged`) and sending the graph's recorded sends (EntityFlags, queued or immediate
  updates); `base::flags::set_local` mirrors ECS flag changes back.
- Save: `io::save` writes `ioEntity` from the node plus `IoProto` (slot names, colours, lines).
- WireTool (`io/wire*.rs`): WireStarted, MakeConnection, RequestClear (+ reconnect message),
  CancelPendingWire, RequestChangeColor. Not ported: monument IO triggers, door line anchors,
  parenting/boat checks, industrial line of sight, RequestClear's LOS/visibility.
- Invoke jitter: under lockstep (`rand::shared`) each repeat draws `DoTick`'s key from the shared
  stream (census-filled: vanilla's number); otherwise from the graph's own stream.
- Not wired: detonator frequency persistence, the 0.25 s delay before CustomDoor pairing.

## Dispatch (`mod.rs`, `ctx.rs`; `rpc_surface/`)

`rpc_router` tries `deployable::on_rpc` after the gameplay, base, privilege and vehicle routers.
The call resolves through `rpc_surface` (docs/server/SERVER.md § Client→server RPCs) to the
declaring class and its conditionals; a failed guard drops the call and logs
`Class.Method: <guard>` under `rsf_server::validate`. Then the family's `Class.Method` handler
runs; a short read is the "RPC Error in <Method>" kick. A declaration with no handler falls
through to `rpc_surface::dispatch::unported`.

`ctx.rs`: argument reads/writes, flags wherever the entity keeps them (`Placed`, `BaseFlags`,
`Restored`, `Held`; an entity with none gets `BaseFlags`), `update` (queued
`SendNetworkUpdate`) / `update_now`, ClientRPCs to a player or the group, `invoke` timers
(`Invoke::Deployable(Timer)`, one `Timer` enum per family), toasts. Families also get
`server_init` (from `lifecycle::server_init`) and a `save` part (from `entity::save`).

The replay compares only `Entities` updates: `SendNetworkUpdate_Flags` (EntityFlags) is not a key,
so IO `MarkDirty` queues are not modelled.

## Families

| Folder | Ported (`Class.Method`) | Not ported |
|---|---|---|
| `electric/` | IOEntity.Server_RequestData (all unpowered: `Client_ReceiveAdditionalData(0,0,0,0)`); ElectricSwitch.RPC_Switch / SmartSwitch.ToggleSwitch / IndustrialConveyor.SvSwitch (On+Busy, immediate update, UnBusy 0.5 s); ElectricalBranch, SeismicSensor, RFReceiver frequency, CustomTimerSwitch.SERVER_SetTime, TimerSwitch.SVSwitch, PowerCounter, PressButton, conveyor filters, SmartAlarm, AppIOEntity.PairWithApp, AudioVisualisationEntity, Candle, SearchLight, Chandelier, FogMachine/SnowMachine, Detonator, RFBroadcaster, PagerEntity, TinCanAlarm arming | power flow (nothing is wired: every entity is unpowered), candle burn, TinCanAlarm endpoint, conveyor transfers, fog fuel, TorchDeployableLightSource, WheelSwitch, CardReader, door manipulator pairing, drones/computer stations (vanilla replies nothing the replay compares) |
| `signs/` | Signage/CarvablePumpkin/PhotoFrame/PartyBalloon lock, unlock, update (CanUpdateSign, PNG checks), NeonSign, OrnateFrame/PartyBalloon configure, WantedPoster, BaseSculpture, SprayCan (entity colour, spray decal, skin toasts), WallpaperPlanner, FishMount, DeployedFigurine; faithful no-ops (trophy, easel, image request, freehand points) | FileStorage images and CRCs, painted-item images, reskins, spray LOS/monument checks, condition loss |
| `media/` | Telephone/MobilePhone (PhoneController call state machine, TelephoneManager numbers via `crate::rand`, directory, saved numbers, names, voicemail stubs; `telephone` snapshot), boomboxes (toggle, radio URL refused, volume), megaphone, microphone stand, instruments (`Client_PlayNote`/`StopNote`) | power (deployed telephones/boomboxes stay unpowered), cassettes and voicemail storage, radio station list, hang-up on destroy |
| `games/` | SpinnerWheel spin/anyone-spin (decelerating spin, update per frame), RustigeEgg, DartsGameBoard (single/multiplayer, scoring), BaseCardGameEntity, BaseArcadeMachine, FrankensteinTable | pool tables (ball physics), darts multiplayer join on mount, card game rounds |
| `farm/` | Growable pick/eat/clone/remove-dying (+ `*All`) and PlanterBox saturation (`crate::farming`, docs/server/FARMING.md), ChickenCoop stats, FarmableAnimal rename/pet, Workbench upgrade panel / experiment start / tech-tree multiplier, ResearchTable.DoResearch start/finish, MixingTable.SVSwitch off; repair bench, recipes as guarded no-ops | hatching, experiment/research results, recipes, tech tree, repair costs |
| `display/` | VendingMachine (open shop/admin, buy start + sounds, sell orders, rotate, shop name; `vendingMachine` snapshot), StashContainer.RPC_HideStash, DoorCloser.RPC_Take | vending transactions and stock, ShopFront, MarketTerminal, Mannequin, WeaponRack, mailboxes |

Kicks follow vanilla only where its coverage shows them (`ServerDeleteVoicemail` without a
voicemail list, `BuyItem` past the order list). `BoomBox.ServerTogglePlay` reads with
`Stream.ReadByte` (−1 past the end), so an empty call is not a kick.

## Replays (2026-10-30, branch on master 662b164)

`tools/replay-gate.sh`: 0/144, 0/116, 0/509, 0/64, 0/139, 0 ForcePosition. Botfarm batch-3
6305 → 5989 of 14152 differ (`ConsoleCommand` −143, `playerattack` −42: later actions no longer
cascade off missing replies); batch-2 10352 → 10354 of 26911 (noise: doplace +2, startreload +1).

Left in this area, by cause:
- Guards: vanilla's IsVisible / IsVisibleTwoWay / MaxDistance refuse calls ours passes (spinner
  wheel, vending rotate, ornate frame, research table and repair bench loot, chicken pet):
  spawned deployables have no baked colliders, so ours' rays see through them.
- Replay remap: a mobile phone's RPCs on its unparented associated entity at the origin stay
  unmapped (s3).
- Unexplained `update(target)` in vanilla's window after `WallpaperPlanner.SERVER_SwitchMode`.

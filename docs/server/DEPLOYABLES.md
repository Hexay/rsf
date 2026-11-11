# Deployable and electrical RPC families

`crates/rsf-server/src/deployable/`: client RPCs on deployables, IO entities and their held
tools that no other module handles. Citations: build 26139947 (`out/decomp/26139947/src/`).

Power flow is ported engine-free in `crates/rsf-io` (IOEntity propagation and work queue,
batteries, gates, splitter/branch, switches, timer, generator, door controllers, lights), checked
against vanilla vectors (`task vectors`, docs/net/PROBES.md § Vectors). Not yet wired into the
server: the `electric/` replies below still assume nothing is powered.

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

## Signs (`crates/rsf-deploy` `signs`)

Engine-free port of Signage (+NeonSign), CarvablePumpkin and PhotoFrame: Can{Update,Unlock,Lock}Sign,
LogEdit, EnsureInitialized, Set/ClearTextureCRCs, Load, Save (`sign` / `photoFrame` / `neonSign`),
ShouldNetworkOwnerInfo (`ownerInfo` for every viewer and on disk), the `EaselId` sync var, neon
colours and speed. `signs/state.rs` builds a sign from prefab (`paintable_sources`), flags, owner
and a restored record, and keeps a `SignState` only after an edit (no archetype move otherwise);
`signs/save.rs` is the Save part. `BasePlayer.CanBuild` is the one engine leaf (`rsf_deploy::env`).

- Vectors: `data/vector-probes/signs.toml` + `data/scenarios/signs.txt` (signs, neon, photo frame,
  pumpkin, skull trophy, fish mount and a bare `player.prefab`); capture
  `SYSTEM=signs FRAMES=800 tools/vectors-run.sh`; `cargo test -p rsf-deploy --test vectors`.
  RPC bodies take an `RPCMessage` the probe can't record: the scenario calls the helpers directly.
- World check (2026-11-11, lockstep, `rsf.end` at 800): `sign.imageIds` (cleared → `[]`), `ownerInfo`,
  `syncVars`, `neonSign`, `photoFrame`, Locked/Reserved3 flags and OwnerID equal vanilla's. Differ:
  editHistory 5 vs 0 (vanilla's bare player gets a bot userID from `BasePlayer.ServerInit` /
  `ReserveBotIds`; ours spawns no player for `player.prefab`, so the scenario's admin step also
  can't run); n1's history absent in vanilla (its `_SaveCache` was warmed before `LogEdit`, which
  sends no update; ours does not model stale save caches); IOEntity `ioEntity` slot names,
  StorageContainer `maxStackSize`, container uids, spawn height ulps (other layers). A
  subclass's own sync vars (OrnateFrame, ShutterFrame) follow EaselId: Save rewrites only its 8 bytes.
- Deferred: FileStorage (upload CRCs = CRC32 of bytes + type byte, the Load pass that clears ids
  whose file is gone and unlocks), editHistory networked for restored Signage, rentable shop
  parents, FishMount.Save (`simpleInt` needs ItemModFishable), SkullTrophy.Save (network names of
  its item), HeadEntity/PaintedItemStorageEntity/Cassette, BoomBox.CurrentRadioIp, easels,
  neon animation (power-driven frame loop), `AdminsCanAlwaysUpdateSigns` as a convar.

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

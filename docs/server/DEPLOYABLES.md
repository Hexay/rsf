# Deployable and electrical RPC families

`crates/rsf-server/src/deployable/`: client RPCs on deployables, IO entities and their held
tools that no other module handles. Citations: build 26139947 (`out/decomp/26139947/src/`).

Power flow is ported engine-free in `crates/rsf-io`, checked against vanilla vectors (`task
vectors`, docs/net/PROBES.md § Vectors) and end states (each part's world check).

Parts:
- DEPLOYABLES-DEVICES.md — electrical device classes, CCTV, computer station, § Elevator.
- DEPLOYABLES-FLUID.md — fluid network, splash, tanks, purifiers, kinetic path, gearbox, water wheel.
- DEPLOYABLES-POWER.md — § Biofuel, § Powergrid.
- DEPLOYABLES-INDUSTRIAL.md — § Industrial (crafter, adaptor, conveyor, hopper).

## IO graph (`crates/rsf-server/src/io/`)

- `IoState` holds the graph by net id. A node exists for a class `rsf_io::kind::of_type` ports
  (truth entities.json fields → `rsf_io::prefab`); other IO classes stay flag-only and their
  wires are invisible to the graph. Nodes are made from the truth `typeChain`
  (`kind::of_chain`): a subclass listed in `kind::INHERITS` (no IO override of its own, checked
  in the decompile) runs its nearest ported ancestor and `Node::ty` names that ancestor.
- Life: `ServerInit` creates the node (+ `Load(fromDisk)`: outputs, generic fields) and runs
  `Init` unless a save loads (then `PostServerLoad` in net id order); a kill runs `Shutdown`.
  After a load `rsf_io::tick::settle` rebuilds the unsaved energies with saved flags kept.
  A fresh instance starts with its prefab's baked flags (truth `flags`). Monument generators
  take their scene instance's powergrid fields from truth `powergrid.json` (`io::powergrid`,
  by position; entities.json has only the prefab's).
- Doors (`io::door`): a door gets a target-only node. DoorManipulator `FindDoor` (1 m Vis,
  nearest), CustomDoorManipulator pairs with its parent door on deploy (lock permission, else
  toast), `DoActionDoorMissing` re-finds through `Io::find_door`. DoorManipulator pairing
  (`door_pair.rs`): `entityRef` (saved) apart from `targetDoor`; Init →
  SetupInitialDoorConnection → FindDoor, which the host answers (`io::door::find_requested`).
- Fuse boxes (`io::fuse`): `HasPassthroughItem` from the `LootInventory`, polled per frame
  (`OnItemAddedOrRemoved` in the frame it changes); decay via rsf-io's invoke (lockstep: the
  boot list's), a broken fuse leaves at once (vanilla: at `DoRemoves`).
- Detonators (`deployable/electric/rf.rs`) broadcast on rsf-io's RFManager while pressed.
- Frame: discharge queue + `ProcessQueue` at the end of Inbound's update chain, IO invokes last
  (`LateUpdate`). Every `with_io` call ends by copying node flags onto the entity
  (`OnFlagsChanged`) and sending the graph's recorded sends (EntityFlags, queued or immediate
  updates); `base::flags::set_local` mirrors ECS flag changes back.
- `IOEntity.ProcessQueue` frame budgets (0.5–1 ms wall time): ours drains every queue. Vanilla can
  split a root's duplicate queue entries (MarkDirty + OnCircuitChanged) over frames, so an igniter
  wired live gets UpdateFromInput twice a frame apart, and ignites twice (repro igniter: one
  `client_setjustattacked` fewer per MakeConnection). The tap's RSF_DETERMINISM unbudgets them
  (tools/tap/src/WorkQueues.cs).
- Save: `io::save` writes `ioEntity` from the node plus `IoProto` (slot names, colours, lines).
- WireTool (`io/wire*.rs`): WireStarted, MakeConnection, RequestClear (+ reconnect message),
  CancelPendingWire, RequestChangeColor. Not ported: monument IO triggers, door line anchors,
  parenting/boat checks, industrial line of sight, RequestClear's LOS/visibility.
- Vectors: data/vectors (electricity), `io-queues`, `io-logic` (memory cell / counter / RAND, every
  call of the capture kept), `io-devices`, `io-kinetic` (`RSF_IO_VECTORS=<dir>` checks one); the world check scenario `data/scenarios/io-world-queue.txt`
  (deployed button pulse, low vs high priority queues).
- Invoke jitter: under lockstep (`rand::shared`) each repeat draws `DoTick`'s key from the shared
  stream (census-filled: vanilla's number); in a replay whose rand.jsonl has `DoTick/<Type.Method>`
  records for that entity, the pinned draw (`rand::jitter`, tools/tap `JitterTap.cs`; docs/net/replay/STREAMS.md §
  Draw log); otherwise from the graph's own stream.
- Not wired: detonator frequency persistence, the 0.25 s delay before CustomDoor pairing.
- Device classes: DEPLOYABLES-DEVICES.md; fluid and kinetic: DEPLOYABLES-FLUID.md.

### Biofuel

DEPLOYABLES-POWER.md § Biofuel.

### Powergrid

DEPLOYABLES-POWER.md § Powergrid.

### Industrial

DEPLOYABLES-INDUSTRIAL.md § Industrial (IndustrialConveyor included).

### Elevator

DEPLOYABLES-DEVICES.md § Elevator.

## Dispatch (`mod.rs`, `ctx.rs`; `rpc_surface/`)

`rpc_router` tries `deployable::on_rpc` after the gameplay, base, privilege and vehicle routers.
The call resolves through `rpc_surface` (docs/server/SERVER-NET.md § Client→server RPCs) to the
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
| `electric/` | IOEntity.Server_RequestData (`SendAdditionalData`: `Client_ReceiveAdditionalData(currentEnergy, passthrough, …)`); ElectricSwitch.RPC_Switch / SmartSwitch.ToggleSwitch / IndustrialConveyor.SvSwitch (On+Busy, immediate update, UnBusy 0.5 s); ElectricalBranch, SeismicSensor, RFReceiver frequency, CustomTimerSwitch.SERVER_SetTime, TimerSwitch.SVSwitch, PowerCounter, PressButton, conveyor filters, SmartAlarm, AppIOEntity.PairWithApp, AudioVisualisationEntity, Candle, TorchDeployableLightSource, SearchLight, Chandelier, FogMachine/SnowMachine, Detonator, RFBroadcaster, PagerEntity, TinCanAlarm arming, CardReader, CCTV, ComputerStation; IO side: § IO graph | TinCanAlarm endpoint, drones |
| `signs/` | Signage/CarvablePumpkin/PhotoFrame/PartyBalloon lock, unlock, update (CanUpdateSign, PNG checks), NeonSign, OrnateFrame/PartyBalloon configure, WantedPoster, BaseSculpture, SprayCan (entity colour, spray decal, skin toasts), WallpaperPlanner, FishMount, DeployedFigurine; faithful no-ops (trophy, easel, image request, freehand points) | FileStorage images and CRCs, painted-item images, reskins, spray LOS/monument checks, condition loss |
| `media/` | Telephone/MobilePhone (PhoneController call state machine, TelephoneManager numbers via `crate::rand`, directory, saved numbers, names, voicemail; `telephone` snapshot), cassettes (`cassette.rs`: recording, save; `cassette_player.rs`: what each player does when one comes or goes), boomboxes (toggle, radio URL refused, volume), megaphone, microphone stand, instruments (`Client_PlayNote`/`StopNote`) | `cassette.clearcassettes`/`clearcassettesbyuser`, radio station list, hang-up on destroy |
| `games/` | SpinnerWheel spin/anyone-spin (decelerating spin, update per frame), RustigeEgg, DartsGameBoard (single/multiplayer, scoring), BaseCardGameEntity, BaseArcadeMachine, FrankensteinTable | pool tables (ball physics), darts multiplayer join on mount, card game rounds |
| `farm/` | Growable pick/eat/clone/remove-dying (+ `*All`) and PlanterBox saturation (`crate::farming`, docs/server/FARMING.md), ChickenCoop stats, sun check (`SunSampler` from bones.json, CanSee) and egg production, FarmableAnimal rename/pet and needs (`farm/animal.rs`: TickHappiness decay, sleep flag, eat/drink from coop slots 1/2, eggs, heal/hurt; a restored chicken's tick phase and timers are unsaved and start as on a load; a replay pins a seen one's tick phase, FARMING.md § Pins), Workbench upgrade panel / experiment start / tech-tree multiplier, ResearchTable.DoResearch start/finish, MixingTable.SVSwitch off; repair bench, recipes as guarded no-ops | hatching, chicken movement, experiment/research results, recipes, tech tree, repair costs |
| `display/` | VendingMachine/NPCVendingMachine/InvisibleVendingMachine on `rsf_deploy::vending` (§ Vending), ShopFront trades, StashContainer (hide, and the nearby players' look that digs it up: `stash`), DoorCloser.RPC_Take | MarketTerminal |
| `racks/` | WeaponRack mount/take/take-all/swap/unload/load-ammo, Mannequin poses/swap/ClearEquipping, HitchTrough.Save on `rsf_deploy::racks` (§ Racks) | loot-panel moves into racks, hitching |
| `traps/` | BearTrap.RPC_Arm, Landmine.RPC_Disarm, ServerInit, invokes, OnAttacked/OnDied, Save on `rsf_deploy::traps` (§ Traps); `trigger.rs`: who enters | PhysX's order of several entering in one step |
| `mailbox/` | Mailbox/DropBox/ApartmentMailbox RPC_Submit, the full flag, owner panel, PlayerStoppedLooting, ApartmentMailbox.Save on `rsf_deploy::mailbox` (§ Mailboxes) | a visitor's InputContainer session, apartment rooms |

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
- World check (lockstep, `rsf.end` at 800): `sign.imageIds` (cleared → `[]`), `ownerInfo`,
  `syncVars`, `neonSign`, `photoFrame`, Locked/Reserved3 flags and OwnerID equal vanilla's. Differ:
  editHistory 5 vs 0 (vanilla's bare player gets a bot userID from `BasePlayer.ServerInit` /
  `ReserveBotIds`; ours spawns no player for `player.prefab`, so the scenario's admin step also
  can't run); n1's history absent in vanilla (its `_SaveCache` was warmed before `LogEdit`, which
  sends no update; ours does not model stale save caches); IOEntity `ioEntity` slot names,
  StorageContainer `maxStackSize`, container uids, spawn height ulps (other layers). A
  subclass's own sync vars (OrnateFrame, ShutterFrame) follow EaselId: Save rewrites only its 8 bytes.
- Sync vars (`signs/sync.rs`, server `deployable/signs/sync.rs`): EaselId (0), OrnateFrame
  FrameText (1) / TextColour (2), ShutterFrame IsShutterOpen (1) — setters, `__GetWeaverID`,
  Write/On/ReadAutoSave/AutoSave/AutoLoadSyncVars. The `Restored` `syncVars` bytes are both the
  vars and `_autosaveBuffer` (grown only when short, so a shorter text keeps the old tail; ours
  rewrites them at the setter, vanilla at the next save — differs only if two edits fall between
  saves; a load drops the tail as vanilla's fresh buffer does). OrnateFrame.ServerInit queues
  TextColour black; `RPC_ConfigureFrame` / `RPC_ToggleShutter` queue the packed send
  (`entity::sync_vars`). ShutterFrame/FlagTogglePhotoFrame `spawnedIo` = the children.json IO
  child, saved as `simpleUID` (`frame_io.rs`). The child's `EntityFlag_ToggleNotify` (On, the
  parent notified; `rsf_deploy::signs::io_flag`, vectors over every toggle the scenario spawns) runs after each of its network updates (`queue_network_updates`, immediate
  sends) and at a fresh spawn; a restored child's first run waits for its first post-load update.
  It drives ShutterFrame.OnFlagToggled and FlagTogglePhotoFrame.OnFlagToggled (`flagsToToggle`).
- Uploads (Signage, pumpkin, PhotoFrame, WantedPoster, photos, maps) are kept by `entity::file_storage`: a cache of 1000
  and `server/<identity>/sv.files.289.db`; in memory without a cfg folder (replays, tests, `rsf.cfgdir none`) or in a
  game install. `SV_RequestFile` and `ImageRequested` answer from it. The id is Ionic's CRC32 of the bytes + type byte
  (equal to vanilla's saved ids, repro `io-neon-frames`).
- A painted sign, frame or pumpkin picked up gives its pictures to the item's `SignContent` entity and gets them back when
  placed (`signs/content.rs`).
- At boot a sign's picture without a file is cleared and a sign without any is unlocked, as vanilla's `Load` does
  (`signs/loading.rs`). Not when the db is missing or was created beside a save with painted signs (`user_version` 1): the
  log then warns at each start until the old server's db is put there. A replay takes `window.files.db` (`rsf.files.seed`,
  in memory); without one its files count as missing, and a live snapshot has no such pass.
- Deferred: editHistory networked for restored Signage, rentable shop
  parents, FishMount.Save (`simpleInt` needs ItemModFishable), SkullTrophy.Save (network names of
  its item), HeadEntity, BoomBox.CurrentRadioIp, easels,
  neon animation (power-driven frame loop), `AdminsCanAlwaysUpdateSigns` as a convar,
  DoServerDestroy/RemoveFromEasel
  (needs the easel's `paintable`), PartyBalloon's sync vars.

## Vending (`crates/rsf-deploy` `vending`)

Engine-free port of VendingMachine (+NPC, Invisible), VendingMachineMapMarker and ShopFront:
sell orders (`AddSellOrder`, `RefreshSellOrderStockLevel`, `GetItemsToSell`, `OutOfStock`,
`CanSellOrBuyItem`, totals), `DoTransaction` and the pending order, `OnInventoryDirty` →
`FullUpdate`, the map marker (`UpdateMapMarker`, `SetVendingMachine`), NPC machines
(`InstallFromVendingOrders` with its random-price draws, `Refill`, `GetMaxStock`, `GetBPState`,
dynamic pricing `HourCheck`/`SalesData`), the shop front's two-party trade (`AcceptClicked`,
`CancelClicked`, `ResetTrade`, `CompleteTrade`). The server side is `display/vending_env.rs`
(`WorldEnv`: flags, invokes, draws at site `NPCVendingMachine.InstallFromVendingOrders`, items in
`vending_items.rs`), `vending_load.rs` (ServerInit/Load/PostServerLoad, NPC invokes),
`vending_save.rs`, `vending_marker.rs`, `shopfront.rs`. NPC prefab data: truth `vending.json`
(tools/truth VendingDump.cs: order assets, RefillTime, StartingStock, shop name, flags, phrase
token, InvisibleVendingMachine manifest and `canRefreshOrders`; `vending_defs.rs`).

- Vectors: `data/vector-probes/vending.toml` + `data/scenarios/vending.txt`; capture
  `SYSTEM=vending FRAMES=1700 tools/vectors-run.sh`; `cargo test -p rsf-deploy --test vectors`.
  `RefreshSellOrderStockLevel(itemDef)` is only `AddSellOrder`'s: the harness recognises it by
  the last order's unset `receivedQuantityMultiplier`. Orders with attachments, ammo or
  instance data, and blueprint refills, are skipped (not modelled).
- Scenario helpers: `rsf.give <tag> <shortname> <amount> [customer]` (both sides; a shop front
  refuses a new item: no owner player), `rsf.set` of `timeToNextSalesUpdate`, `vendorPlayer`,
  `customerPlayer`; ours spawns `player.prefab` as a sleeper with the next bot `userID`.
- World check (lockstep, `rsf.end` at 1600): the player machine's orders, stock,
  stats (customers, purchase history on det mode's epoch), the NPC machine's installed orders,
  stock, sales data, shop name, token, flags and skin, the shop front's flags and the loaded
  shopkeeper machines (orders from `vmoManifest[vmoIndex]`) equal vanilla's. Differ:
  `timeToNextSalesUpdate` by 0.125 (HourCheck jitter, unpinned without `rsf.detfill`), the
  restored `nextRefresh` clock by one frame (persist/clocks.rs), a fresh NPC machine's empty
  `decayEntity`/`ioEntity` (non-construction spawns get neither), IOEntity slot names, reinstalled
  weapons' held entities, spawn height ulps; bot players' health/metabolism/flags.
- Drone marketplace: `deployable::market` (terminal, charge, the delivery drone's errand and flight).
- Rentable shop: `deployable::rentable` (renting, its sync vars, the customers' panel, the owner's stock, orders, name and sales).
- Deferred: a rentable shop's hourly rent, takeover, closing and break-in, InvisibleVendingMachine
  `CheckSellOrderRefresh`, blueprints (no `blueprintTarget` on server items), item volume
  (assumed 0), deep-sea pricing bypass, the stats panels (`SV_Request*Data` answer empty),
  `CanAcceptItem`/`CanMoveFrom` callbacks and `AutoSaveSyncVars`, ShopFront `PlayerOpenLoot` /
  `PlayerStoppedLooting` trader assignment and the customer container in loot updates,
  `TryUpdatePosition` for parented machines.

## Racks (`crates/rsf-deploy` `racks`)

Engine-free port of WeaponRack (+WeaponRackSlot: the cell grid, `GetBestPlacementCellIndex`,
`GridCellsFree`, mount/give/swap/unload/load ammo, `OnItemAddedOrRemoved`, Load/Save), Mannequin
(`ItemFilter` with ItemModWearable.CanExistWith, poses, `SwapPlayerInventoryWithContainer`,
`ClearEquipping`, Save) and HitchTrough.Save. Item data: truth `racks.json` (tools/truth
RacksDump.cs: WorldModelRackMountConfig per item, wearable occupation masks and
`blockFromMannequin`, ItemModBackpack items). Server side `deployable/racks/`: a rack's slots
live in its `Restored` record's `weaponRack` (`with_rack` loads, runs the port, saves back: no
new component); a mannequin's pose in the auto-saved sync var bytes; moves go through `env.rs`
(held entities follow: `on_entered_loot`/`on_given_to_player`). Rack lights and the trough's
water storage are truth children.

- Vectors: `data/vector-probes/racks.toml` + `data/scenarios/racks.txt`; capture
  `SYSTEM=racks tools/vectors-run.sh`. `Server_RequestSwap` skips (its RPCMessage player is not
  graphed; the world check covers it). Scenario item refs: `<tag>/<main|belt|wear>/<slot>` or
  `<tag>/<slot>`; `rsf.give` creates as ItemManager.Create (held entities, contents).
- World check (lockstep, `rsf.end` at 480): the three racks' `weaponRack` slots (item,
  grid cell, rotation, ammo, condition, reload time), inventory layout and `allowedContents`, the
  mannequin's clothing, flags, pose sync var and container flags, the player's belt/main layout and
  the trough's `ioEntity` equal vanilla's. Differ: item/held/child ids (vanilla's world takes more
  ids between steps), the trough's apple spoil timer (172790 vs 172800: food spoiling does not
  run in a hitch trough), bot player health/metabolism/flags.
- Deferred: loot-panel moves into or out of a rack (`InventoryItemFilter`, stale `Used` slots),
  SnowballGun ammo redirect, hitching horses, mannequin wear-conflict rules
  (`WearItemCheck`), vectors for `LoadWeaponAmmo`/`SwapPlayerWeapon`/`MountBackSlot`.

## Traps (`crates/rsf-deploy` `traps`)

Engine-free port of BaseTrap.Arm and its deployables: BearTrap (ServerInit → Arm + 120 s
corpse reset; `ObjectEntered` while armed → `DelayedFire` 0.05 s later: the entered entity's
`OnAttacked` with Bite 50 + Stab 30 at the trap's position, a 1800 s corpse reset, `Fire`, `Hurt(25)`
on itself; `OnAttacked` springs it on a melee hit over 20 or any over 30; `RPC_Arm`) and Landmine
(ServerInit: `On` off, `Arm` 1.5 s later; entered before that → `blocked`, Arm cancelled, re-armed
by `OnEmpty`; entered armed → `Trigger` (`Open`, `triggerPlayerID`); `OnEmpty` triggered →
`TryExplode` 0.05 s; `Explode`: health to max, the effect, `RadiusDamage` (damageTypes from
entities.json, 2–3 m, mask 2263296, line of sight) — it hits the mine itself, whose `OnDied`
draws `Random.Range(0.1, 0.3)` for an `Explode` the `Kill` then cancels; `OnDied` → `Explode` after
that draw; `RPC_Disarm` by anyone but the trigger player: 15 % (`Random.Range(0, 100)`) it goes
off, else the `trap.landmine` item (PickedUp) and `Kill`; `Save`: `landmine.triggeredID`, network
only). Server side `deployable/traps/`: `with_trap` builds the model from flags and `TrapState`
(inserted only once a field is set), hooks in `melee::on_attacked` / `melee::on_died`. `trigger::step`
(`BaseTrapTrigger`) runs at each physics step. No trap and no animal has a Rigidbody, and PhysX pairs no
two statics: awake players spring a trap, animals and sleepers don't.

- Vectors: `data/vector-probes/traps.toml` + `data/scenarios/traps.txt`; capture
  `SYSTEM=traps FRAMES=420 tools/vectors-run.sh`. The callee probes (BaseEntity.OnAttacked
  overrides, BaseCombatEntity.Hurt, DamageUtil.RadiusDamage, SeismicSensor.Notify,
  BasePlayer.GiveItem, Kill) pin the hit, Hurt, radius-damage list/radii, item and kill args; their
  own vectors are not kept. `Random.state` is unmodelled where the draws are the engine's
  (DecayEntity.ServerInit, a player's OnAttacked, RadiusDamage's self-hit).
- World check (lockstep, `rsf.end` at 420): b1's flags and health (175 after Hurt 25),
  m4's flags (On|Open), the blasts' victims (m1/m2/m3 exploded, b2 and p2 killed, m5 disarmed into
  p4's belt) equal vanilla's. Differ: pl — vanilla's scenario bot is awake and goes wounded at 11
  hp, ours is spawned Sleeping (not `EligibleForWounding`) and dies; bot health/metabolism/flags,
  ids, spawn heights (≤ 23 ulps).
- Deferred: the `BaseTrapTrigger` volume (nothing enters a trap on its own; ObjectEntered/OnEmpty
  run only from `+rsf.scenario`), `SeismicSensor.Notify`, `Landmine.OnGroundMissing`, pickup
  (`CanCompletePickup` is `base::pickup`'s).

## Mailboxes (`crates/rsf-deploy` `mailbox`)

Engine-free port of Mailbox (+DropBox, ApartmentMailbox): `PlayerIsOwner` (Mailbox: `CanBuild`;
DropBox: `PlayerBehind` = behind the box with line of sight from the eyes to `EyePoint`, mask
2162688; ApartmentMailbox: its `Room`'s auth, none outside an apartment), `RPC_Submit` (refused
while `IsFull`) → `SubmitInputItems` (each input item the inventory takes, the drop sound, a
non-owner's sets `On` and a note gives `SEND_MAIL`), `OnItemAddedOrRemoved` → `MarkFull`
(`Reserved1` = `shouldMarkAsFull` and no free slot) for both containers, `ItemFilter`
(`allowedItems`), `PlayerStoppedLooting` (auto-submit, a full box drops slot 0, `Open` off, an
owner's clears `On`), `PlayerOpenLoot` (the owner's `ownerPanel`), `CanOpenLootPanel`. Server side
`deployable/mailbox/`: no component (flags and the two containers are the state: `LootInventory`,
`base::mailbox::MailboxInput`); hooks in `loot::panel` (open, close), `loot::deposit` and
`base::storage::after_take` (added/removed). `InputSlotCount` and the panel/sound fields come from
entities.json; DropBox's `EyePoint` (0, 0, −0.5) is the vectors' recorded position (no child
transforms in truth).

- Vectors: `data/vector-probes/mailbox.toml` + `data/scenarios/mailbox.txt`; capture
  `SYSTEM=mailbox FRAMES=320 tools/vectors-run.sh`. RPC_Submit reads only `msg.player`: the
  scenario calls it with a player tag; `rsf.give <box> <item> <n> input` fills the InputContainer
  (both sides). RPC_Submit vectors whose owner check is nested under SubmitInputItems skip.
- World check (lockstep, `rsf.end` at 300): the three boxes' flags (mb1 full, ap On,
  db Open after the owner's PlayerOpenLoot), inventory and InputContainer contents and slots equal
  vanilla's; the full box's dropped note is a world item on both sides (unpaired: its id follows
  the item uids). Differ: item and container uids (id allocation), ap's empty
  `decayEntity` (vanilla saves one; ours spawns the apartment prefab without), bot
  health/metabolism/flags, spawn heights (ulps).
- Deferred: a visitor's session on the InputContainer (`AddContainers`: the loot session holds one
  `LootInventory`, so a visitor's open — `panelName`, refused when full — shows the inventory;
  refusing it outright lost RPC_OpenLootPanel in regress `estvel-tickdt`), ApartmentRoom auth and `roomId`,
  `ApartmentMailbox.Load` of `roomNumber`, `twitch_dropbox` specifics.

## Replay divergences left

- Guards: vanilla's IsVisible / IsVisibleTwoWay / MaxDistance refuse calls ours passes (spinner
  wheel, vending rotate, ornate frame, research table and repair bench loot, chicken pet):
  spawned deployables have no baked colliders, so ours' rays see through them.
- Replay remap: a mobile phone's RPCs on its unparented associated entity at the origin stay
  unmapped (s3).
- Unexplained `update(target)` in vanilla's window after `WallpaperPlanner.SERVER_SwitchMode`.

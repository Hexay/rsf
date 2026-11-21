# Base life (M5 W1)

`crates/rsf-server/src/base/`: doors, code and key locks in entity slots, storage boxes (locks,
pickup), sleeping bags/beds and respawning at them, ovens (campfire, furnace). Scope:
docs/design/M5.md. Citations: build 26139947 (`out/decomp/26139947/src/Assembly-CSharp/`):
Door.cs, AnimatedBuildingBlock.cs, BaseLock.cs, CodeLock.cs, KeyLock.cs, Deployer.cs,
BaseEntity.cs (slots, `SetParent`, `Save`), StorageContainer.cs, BoxStorage.cs,
BaseCombatEntity.cs (pickup), SleepingBag.cs, BasePlayer.cs (`SendRespawnOptions`,
`GetRespawnOptionsForPlayer`, `RespawnAt`), ConVar/Global.cs (`respawn_sleepingbag*`),
BaseOven.cs, ItemModCookable.cs, ItemModBurnable.cs, CookableItemInfo.cs, Item.cs, Planner.cs,
BuildingPrivlidge.cs (`CanAdministrate`), TriggerTemperature.cs, TriggerComfort.cs.

## Data

| Source | What | Read by |
|---|---|---|
| entities.json `fields` | Door (`canTakeLock`, `hasHatch`, `canHandOpen`, `canReverseOpen`, `knockEffect`, `open/closeAnimLength`, closer/knocker slots), BaseLock (`itemType`, `CanRemove`, CodeLock effects, `keyItemType`), SleepingBag (`secondsBetweenReuses`, `niceName`, `spawnOffset`, `RespawnType`, …), BaseOven (`temperature`, `fuelType`, `smeltSpeed`, slot counts, `startupContents`, …), StorageContainer (`isLockable`, `onlyOneUser`, `needsBuildingPrivilegeToUse`), `pickup` | `truth::base_fields` (`Fields::base`) |
| items.json | `ItemModCookable` (`CookableItemInfo`), `ItemModBurnable` | `truth::base_items` (`ItemDefinition::base`); `Item::cook_time` (saved as `cooktime`) and `Item::fuel` from `OnItemCreated` |
| `out/building/<build>/extra.json` (**new bake**, beside placement.json; placement.json is unchanged) | `placebake --bundles <install>/Bundles --extra lock.code.prefab,lock.key.prefab,door_key.item.prefab,campfire.prefab,furnace.prefab,furnace.large.prefab --out …/extra.json` (full asset paths; every MonoBehaviour of the named prefabs with root-space node poses): the locks' `Deployable` (`toSlot`, slot Lock, `lock-code-deploy` effect — the key lock uses it too), `door.key`'s `ItemBlueprint` (25 wood, 0.1 s; not user craftable, so blueprints.json lacks it), the fires' `TriggerTemperature`/`TriggerComfort` | `base::defs::BaseDefs` (`BuildingDefs::extra`); missing → a warning, no locks deploy, no key blueprint |

## Entities

- **Flags** (`base::flags`): a placed construction's in `Placed`, a lock's in `BaseFlags`, a
  restored one's in `Restored`; `set_local` runs `OnFlagsChanged` (doors, heat triggers).
- **Slots** (`base::slots`): `Slots` on the parent, `Child {parent, bone}` on the lock
  (`SetParent(parent, "lock")`). Snapshot: the child's `parent {uid, bone}` with local pose 0
  (the anchor bone is not baked; the lock's world pose is the parent's), the parent's
  `entitySlots` while a slot is taken (`HasAnySlot`). A child shares the parent's group and dies
  with it (`entity::kill`). `HasSlot`: doors (lock if `canTakeLock`, upper modifier, closer,
  knocker), cupboards, lockable storage.

## RPCs and commands

| Vanilla | Port |
|---|---|
| `Door.RPC_OpenDoor` / `RPC_CloseDoor` / `RPC_KnockDoor` / `RPC_ToggleHatch` (`MaxDistance(3)`) | `CanInteract(usableWhileCrawling)`, `canHandOpen`, not busy/locked, the lock's `OnTryToOpen`/`OnTryToClose`, `canReverseOpen` side (`Reserved1`), `Open` + `SendNetworkUpdateImmediate`; knock: 0.5 s apart, a `DoorKnocker` in `LowerCenterDecoration` sends `ClientKnock(player.position)` to its group, else `knockEffect` on the door; hatch: `Reserved3` |
| `AnimatedBuildingBlock.UpdateAnimationParameters` / `OnAnimatorFinished` | see § Doors; `Busy` lasts the animator state's length (truth `doorclips.json`; hinged 1.25 s / 0.667 s), not `open/closeAnimLength` (the drawbridge closes in 0.967 s against 4); the leaf colliders exist only while neither open nor busy (ours: the door prefab's baked colliders removed/added) |
| `Deployer.DoDeploy` (`IsActiveItem`; `Ray`, `EntityID`) → `DoDeploy_Slot` | item amount, `CanBuild` and `IsBuildBlockedByMonument` (a 0.1 m sphere at the player in a monument-tagged Prevent_Building collider, `building::volume::build_blocked_by_monument`) → `error_buildpermission`, `HasSlot` + empty, `Distance ≤ 3` (`error_toofar`), `CanBuild(target bounds)` (`error_buildpermission`), create + parent + `OwnerID` (a lock's `LockState.owner`, else `OwnerId`; on disk as `ownerInfo`) + `OnDeployed` (KeyLock's key code and `Lock`; BaseCombatEntity's item ownership) + spawn (`lifecycle::server_init`: a storage monitor's IO slots), `SetSlot`, place effect at the parent, `HeldEntity.UseItemAmount(1)` (the last unit: `Client_OnPreDestroyViaItemSpent` to the held entity's group first) |
| `BaseLock.RPC_TakeLock` | unlocked + `CanRemove`: the lock item (skin) given, slot cleared, `Kill` |
| `CodeLock.RPC_ChangeCode(String, Bit guest)` / `TryLock` / `TryUnlock` / `UnlockWithCode(String)` (`MaxDistance(3, CheckParent)`) | 4 digits (`IsNumeric`'s .NET `$`), the first code locks, code/guest code reset their list to the setter; `UnlockWithCode` whitelists/guest-lists (code-changed effect), a wrong code: denied + shock effects, `Hurt((wrong+1)×5, ElectricShock, lock, useProtection: false)`, the count resets after 60 s, warning toast past 5, `Reserved11` lockout at `codelock.maxfailedattempts` 8 for `lockoutcooldown` 900 s; `MarkGroupUpkeepDirty`; snapshot `codeLock {hasCode, hasGuestCode, hasAuth, hasGuestAuth}` per viewer |
| `KeyLock.OnDeployed` / `RPC_Lock` / `RPC_Unlock` / `RPC_CreateKey` | `keyCode = Random.Range(1, 100000)` and locked for the deployer; permission = owner or a `door.key` with `instanceData.dataInt == keyCode` (main/belt/wear); `CreateKey`: `CanCraft` → `CraftItem` with the instance data (craft tasks carry it, `craft::crafter::craft_item_with`); the first key locks; snapshot `ownerInfo` (own id for the owner, else 0) |
| `StorageContainer.PlayerOpenLoot` gates | `IsLocked` → "storage.locked", `onlyOneUser` while open → "storage.in_use", `CanBeLooted`'s vehicle modules (`EngineStorage` needs its engine module; a module off a car refuses; a running `ModularCar` only for its riders: `vehicle::loot::modules_allow_loot`), `needsBuildingPrivilegeToUse`, the lock's `OnTryToOpen` → "error_containerlocked" (`loot::panel::rpc_open_loot` calls `base::storage::can_open`) |
| `ContainerIOEntity` / `ItemBasedFlowRestrictor` / `PowergridFuseBox` inventories (`loot/container_io.rs`, fields `truth::container_io`) | `CreateInventory` at `ServerInit` (`numSlots`, `maxStackSize`, `allowedContents`, `onlyAllowedItem`/`validPassthroughItems`; the save's `storageBox` at `numSlots`; `LiquidContainer.startingAmount`); `RPC_OpenLoot` (IsVisible 3, `CanInteract`; ContainerIOEntity: `needsBuildingPrivilegeToUse`, `onlyOneUser` while open → "storage.locked", the lock) → panel `lootPanelName`; the fuse boxes keep `Open` after looting. Left out: vending machines (`deployable/display`), turrets, car lifts, loot fridges; FogMachine's fuel flag on close. `Drone.SV_OpenStorage` (IsVisible 3) opens its `DroneStorage` child (`loot/drone.rs`; the body sweep and safe-zone gates not ported) |
| `BuildingPrivlidge.CanAdministrate` / `RPC_Rotate` | the lock's `OnTryToOpen` gates AddAuthorize/RemoveSelfAuthorize/ClearList; a locked lock blocks rotation |
| `BaseCombatEntity.RPC_PickupStart` (`MaxDistance(3)`) | `ShouldDisplayPickupOption` (`enabled`, `requireBuildingPrivilege` → `CanBuild`, `requireHammer`; Door: open and no lock; SleepingBag: authed or the deployer), `CanCompletePickup` (storage: lock → `pickuperrors_itemhaslock`, `requireEmptyInv` → `pickuperror_iteminventorymustbeempty`; boxes/ovens with children → `itemhasattachment`) as `Client_ShowFormattedErrorToast(format, item token)`; the item (count, skin, `ownership.pick_up`, condition from health − `subtractCondition`), `GiveItem(PickedUp)`, the inventory handed over in slot order, `Kill` |
| `SleepingBag.Rename` / `AssignToFriend` / `RPC_MakePublic` / `RPC_MakeBed` / `RPC_ShowOnCompass` (`IsVisible(3)`) | as vanilla with `max_sleeping_bags` 15 and everyone's `client.bagassignmode` 0; rename: no word filter, > 24 UTF-16 units → 22 + ".." |
| `Planner.DoBuild`'s `CanBuildBed` | after the LOS check: Blue_Long "bag_limit_update" `n/15`, or Red_Normal "bag_limit_reached" and refused |
| `OnPlaced` → `SetDeployedBy`, `ServerInit`, `DoServerDestroy` | deployer + `SetBagTimer(Placed)` (unlock = now + `secondsBetweenReuses`: bag 300 s, bed 120 s), into `bagsPerPlayer`, `NotifyPlayer` (`SendRespawnOptions`); destroyed: out of the lists, deployer told |
| `global.respawn_sleepingbag <id>` / `respawn_sleepingbag_remove <id>` | dead only; "Missing sleeping bag ID"; `CanRespawn` (5 s) "You can't respawn again so quickly, wait a while"; `SpawnPlayer`: the player's bag, `unlockTime` past, not underwater → `RespawnAt(position + spawnOffset, bag yaw)`, `SendRespawnOptions` (before the timers restart, as vanilla), `SetBagTimer(Respawned)` on every bag within `respawnresetrange` 50 m, "Couldn't spawn in sleeping bag!"; remove: unassigned, options re-sent |
| `GetRespawnOptionsForPlayer` | each bag: id, name, position, type (Static if `isStatic`), `GetUnlockSeconds`, state (Underwater below y 0), corpse (`Reserved14`), compass, favourite — in every `OnRespawnInformation` (`combat::respawn::respawn_information`) |
| `Locker.RPC_Equip(Int32 set)` (`IsVisible(3)`, `base/locker.rs`) | set < 3, not `IsEquipping` (`Reserved1`), alive, the lock's `OnTryToOpen` ("Container locked"); `SwapPlayerInventoryWithContainer` (wear ↔ the set's 8 attire slots, belt ↔ its 6 belt slots, refused items dropped at `GetDropPosition`; `Locker.ItemFilter`); a swap plays `equip_zipper` on `spine3` and sets `Reserved1` for 1.5 s. Not ported: `CanBeLooted`'s other gates |
| `BaseOven.SVSwitch(Bit)` (`MaxDistance(3)`) | lock permission ("Container locked"), `needsBuildingPrivilegeToUse`, `StartCooking` / `StopCooking` |

## Ovens

`ServerInit`: capacity = fuel + input + output slots (campfire 4, furnace 6); a new oven gets
`startupContents` (campfire 50 wood); a restored lit one cooks. `ItemFilter`: never slot -1,
outputs (any cookable's `becomeOnCooked` at this temperature, the fuel's byproduct) refused from
players, every item only within its range (fuel, input, output; burnables first). Deposits from
the loot panel go through the oven's `MoveToContainer` (`base::oven_items::move_into`: highest
stackable slot, `GetIdealSlot`, first slot the filter takes; no swaps) and `OnItemAddedOrRemoved`
(cook time reset, OnFire/Cooking cleared, `UpdateIsCooking` → `Reserved10` +
`SendNetworkUpdate_Flags`). `StartCooking`: container temperature = 200 (Cooking) / 1000
(Smelting) / …, `On`, into the cook queue. The queue (`base::cook::tick`, every frame) cooks
whole 0.5 s steps once more than 0.5 s passed: inputs flagged Cooking, `IncreaseCookTime(dt ×
smeltSpeed)` split between the Cooking items, each `CycleCooking` (`cookTimeLeft -= delta`; past
zero `1 + ⌊overflow / cookTime⌋` items cook into `amountOfBecome` each, fraction rolled, onto a
stack with `amount + n < stackable` or a new item; the overflow carries), then the fuel burns
`dt × temperature / 200` and at ≤ 0 `ConsumeFuel` (byproduct when `Random.Range(0,1) >
byproductChance`; the last unit removed). No fuel → `StopCooking` (15°, flags off). Looters get
`UpdateLoot` only after a vanilla `MarkDirty` point (flags set, 5 s cook-time buckets, amounts).
Heat: the prefab's `TriggerTemperature`/`TriggerComfort` (extra.json) as the metabolism's
`TemperatureTrigger`/`ComfortTrigger`, `on` = `Flags.On` (`base::heat`, the `EntityFlag_Toggle`).
Rates (furnace, smeltSpeed 3, one ore stack): 1.5 s of cook time a step → a metal fragment every
6⅔ steps (3.33 s); a wood lasts 4 steps (2 s), 75 % charcoal.

Port: `crates/rsf-deploy` `ovens` (BaseOven, Stove, Composter, ElectricOven; the server side is
`base::oven_model::with_model`, which builds the model from the prefab fields, flags,
`LootInventory` and the `Oven` component, then writes it back). Composting is
`ItemModCompostable` as a CookableItemInfo (fertilizer, 300 s, 29–31°, no Cooking flag); a
composter's `CanRunWithNoFuel`, a Stove's AlwaysOn, ElectricOven's `IsPowered` (its
`ElectricFurnaceIO` child's `Reserved8`) and `OvenFull` → `PauseCooking` are ported. Removed items
keep vanilla's deferred `Item.Remove`: they stay in the model's list (amount 0, position -1, still
findable by `FindBurnable`) until the heartbeat's `DoRemoves` (`item::removes::Removal::Oven` →
`base::cook::purge`), so the last wood burns one more step. Visual food (`cookingItems`,
`CookVisuals`) is ported.

Vectors: `data/vector-probes/ovens.toml` + `data/scenarios/ovens.txt` (furnace, large furnace,
campfire, BBQ, refinery, composter, apartment stove, electric furnace, a full-output furnace);
capture `SYSTEM=ovens tools/locked.sh vanilla sh tools/vectors-run.sh` (FRAMES=2600). 32 fns,
all pass. Skipped: the first `IsOutputItem`'s material-cache build (prefab reads with no oven),
ModularCarOven. Oracle gotchas: `IsMaterialInput` reads `cookingTemperature` twice;
`ItemFilter` evaluates `IsOutputItem` before the player check; `CookVisuals` rounds once from
double; a new item's uid is not compared (`inventory.itemList.*.uid`).

World check (2026-11-12, lockstep, `rsf.give`/`rsf.call StartCooking|StopCooking` via
`base::oven_scenario`, `replay statediff --show <id>` per tag): slots, cooked amounts, cook
times, temperatures and flags match on the stove and the composter. Elsewhere only
`Random`-driven fields differ: byproduct (charcoal) counts, the order in which output slots fill,
and the step at which the full-output furnace stops. The charcoal rolls run on per-site streams
and are not pinned, so which ovens they hit changes from run to run. Other differences: cooked food's spoil timer (`instanceData.dataFloat`, not part of
this port), the stove's `decayEntity`, and the electric furnace, which is unpowered on ours
(no `rsf.wire`, and no `ElectricFurnaceIO` in rsf-io).

## Fireworks (`base::firework`)

`BaseFirework` / `RepeatingFirework` (fields in entities.json → `truth::firework`): heat damage
(`OnAttacked`) → `StaggeredTryLightFuse` (`maxActiveFireworks` 25 when `limitActiveCount`, the
0.1–0.3 s draw) → `TryLightFuse` (OnFire, the global group) → `Begin` after `fuseLength` (On,
`EntityFlags`; a repeating one sends `RPCFire` to its group every `timeBetweenRepeats`,
`maxRepeats` times) → `OnExhausted` (Reserved8, back in its cell) → `Kill` after
`corpseDuration`. Not ported: `Ignite` (torches), pattern designs (`PatternFirework` RPCs),
`ConfettiCannon`. A firework lit before a botfarm window is not in its `.sav` (vanilla stops
saving it) and is not rebuilt (batch-3 s5).

## Loot swaps and nested containers (`loot::swap`, `loot::nested`)

- Swaps both ways (`Item.MoveToContainer`'s swap branch): a loot item dropped on an occupied
  player slot (`swap::from_loot`), and a player item dropped on an occupied loot slot
  (`swap::to_loot`): the occupant takes the incoming item's slot, `CanMoveTo` both ways first. A
  partial amount is `MoveItem`'s split: the part first takes a free slot of its own container
  (none: nothing moves) and swaps from there. No corpus covers either.
- Item containers inside the looted one (a backpack's, a weapon's `contents`):
  `PlayerLoot.FindContainer`/`FindItem` reach them for MoveItem in and out, and a change to one
  (`ItemContainer.MarkDirty` → parent item → its container → `onDirty`) re-sends the panel once
  (`nested::take_dirty` in `loot_tick`). Attachment slots still refuse every item
  (`ItemContainer::can_accept_item`'s TODO).

## Tests (`tests::base_*`, fixture `tests/data/base_fixture.json`)

The fixture is 26139947's records for the boxes, furnace, campfire, bag, bed, locks, door,
deployer and hammer, their items and pooled names, and extra.json (regenerated by a scratch script
reading out/truth/26139947, placement.json and extra.json; the building fixture merges it).

- Doors: open → `Open|Busy` immediately, a close refused while busy, `Busy` off after 1.25 s,
  close → `Busy` 0.667 s, the leaf colliders gone while open/busy; knock effect at most 2/s;
  out of reach ignored.
- Code locks: into the door's slot (parent bone "lock", local pose 0, door `entitySlots`,
  deploy effect, item used), non-numeric code ignored, the first code locks (`hasCode`,
  `hasAuth`), the lock dies with the door; a stranger denied (denied effect) and the owner let
  through (unlock effect); the code whitelists; a guest code (only while unlocked) guest-lists
  (`hasGuestAuth` in that player's view); shocks 5, 10 … 40, warning toasts from the 6th, entry
  blocked at 8 and cleared after 900 s; `RPC_TakeLock` only unlocked, the item back, slot cleared.
- Key locks: locked at deploy (`ownerInfo` 7), a stranger refused, `RPC_CreateKey` →
  `note.craft_add "1" "-1112793865" "1" "0"`, the key's `dataInt` = the lock's code, 25 wood,
  the key opens and unlocks for another player.
- Locked box: the stranger gets "Container locked", the owner the panel; pickup refused
  (`itemhaslock`). Locked cupboard: a stranger's AddAuthorize refused.
- Loot items (`base_loot_items`): a player item, whole and split, dropped on an occupied box
  slot swaps; a deposit into and a take from a container nested in the box re-send the panel; a
  change inside it re-sends it once.
- Boxes: deploy (150 hp, item used), panel `generic_resizable` 18 slots (large: 48, 300 hp),
  deposit, `requireEmptyInv` toast, withdraw, hammer pickup (`note.inv … "2"`).
- Bags: deploy toast "1"/"15", snapshot (name, assigned, team label), options with ~300 s;
  rename truncation; death screen lists the bag, refused before 300 s, respawn at its position
  after, options sent with 0 s then the timer at 300 s; unassign; a destroyed bag leaves the
  options; a bed: type 2, 120 s, spawn 0.6 m up.
- Furnace: 6 slots, wood → slot 0, ore → slot 1, fragments refused from the player; on and
  cooking; after 6 steps nothing, step 7 the first fragment with 9.5 s left, 19 wood; 40.7 s:
  10 fragments, no ore, no wood, 5–20 charcoal, off, 15°, no item flags. Campfire: 4 slots, 50
  startup wood, heat trigger 45° / 2.5 m off until lit, chicken cooked at step 30 into an output
  slot.

## Replays (2026-10-25, merged with master 7269f30)

No corpus session deploys a door, lock, box, bag or oven, so the replays guard against
regressions only: `task replay:new N=1` 0 of 144 differ; `N=2 MODS=76561199362959075` 0 of 116
(a first run under load showed 2: one AK-shot belt update shifted a window, the known artefact);
`task replay` (25675327) life 1 2 of 64, life 2 5 of 139 — the baselines.

2026-10-28, M5 session (`tools/replay-gate.sh`): 51 → 36 of 509 differ. The furnace withdrawal
onto an occupied slot now swaps (the sulfur ore goes back into the furnace), which fixed the
furnace's later overflow drops and the inventory layout that made the large box's DoPlace fail
("not the active item") and every box move after it. Loot-spawned items get their held entity and
contents (`ItemManager.Create` + `OnVirginSpawn`). Left: #192 the cupboard's upkeep payment lands
~0.1 s later than vanilla's (its UpdateLoot merges with the next move's); #313 an overflow
drop's `UpdateItem` 0.12 s late (cook-step phase); #420 → #458/#459 the AK dropped at #418 rests
3.5 m from the eyes (dropped-item physics), so its pickup and the later belt moves differ.

Later 2026-10-28 (merged with master's 14/509): 8 of 509. The sim loops at 240 fps (SERVER-NET.md § Architecture), so the upkeep
payment (#192), the overflow drop (#313) and a give's container update (#325) land on vanilla's
frame, and `InventoryUpdate` follows vanilla's recorded runs (docs/net/replay/HOW-IT-WORKS.md § How it works (Pins) `inventory_ticks`); a
kill regroups first (`entity::regroup`), so a sunk junk pile sends its out-of-sight viewer one
EntityDestroy (#43). Left in this area: #26 a hit with no initiator (likely a cactus decor
hurt trigger, not simulated); #27 a monument's `keycard_green_pickup` respawning far away, never
pinned (no population places it), so its `UpdateItem` is missing. Vanilla's own `Time.time` lags
after server hitches (`Time.maximumDeltaTime` 0.125, Bootstrap; e.g. `inventory.endloot` at
438.9 s answered 110 ms late), which moves its invoke/cook grids against ours: a lockstep replay
cannot follow that.

## Doors (`crates/rsf-deploy` `doors`, `base::door_model`)

Engine-free port of Door's state machine for every subclass (gates, garage, hatch, bar, apartment
doors): SetOpen / CloseRequest / ForceOpenNPCDoor / SetLocked, StartCheckingForBlockages and the
push boxes (below), OnFlagsChanged with
AnimatedBuildingBlock.UpdateAnimationParameters (a changed open state sets `Busy`; init/first call
snaps), DoorCloser.Think (every door flag change re-arms `SendClose`, 3 s) and SendClose (a closer
with children re-arms, else the parent's CloseRequest), HasSlot, InitializeNpcInteraction (a door
that can take a lock is never NPC-openable), IsNpcOpenable, GetPlayerLockPermission, Save/Load
(`door` for every door class, `canNpcOpen` after InitializeNpcInteraction, a restored record's
`canHandOpen`/`isSecurityDoor` kept and used by the RPCs; `apartmentDoor`). `door_model` builds the
model from prefab fields + flags + `DoorState`; its `WorldEnv.set_flag` re-enters
`base::on_flags_changed` as `SetFlag` does. The server's RPC guards stay in `base::door`.

- `Busy` end: `SendMessageToEntityOnAnimationFinish` sends `OnAnimatorFinished` once the playing
  state's normalizedTime reaches 1, so `Busy` lasts that state's length. Truth `doorpush`
  (`RSF_TRUTH_ONLY=doorpush`) measures it per prefab → `doorclips.json` (`truth::door_clips`);
  `open/closeAnimLength` only time the push-box invokes. They differ on the drawbridges, vent,
  elevator, bunker/NMS hatches (close field 4.0), double doors (0.625 vs 1.25 / 0.667), the
  animal gate and the shipping container. SmallRamp (several states) keeps the fields.
- Push boxes (`doors::push`, `base::door_push`): StartCheckingForBlockages' Enable/Disable invokes
  are kept on `DoorState` (an invoke or new component would re-archetype every opened door), the
  boxes posed from truth `doorboxes.json` at the clip's normalizedTime and overlapped at each
  physics step (`hurt::physics_stepped`); a box's first content runs OnObjects (blocker filter,
  dot check, ReverseDoorAnimation: the other clip runs from `1 - normalizedTime`, SetOpen
  suppressed, StopCheckingForBlockages, `OnDoorInterrupted`). Contents by owner entity, not per
  collider GameObject; reverse-way (`Reserved1`) clips use the normal clips' poses and lengths.
  Vectors: `data/vector-probes/doorpush.toml` + `data/scenarios/doorpush.txt` (a car parked in a
  closing garage door reverses it; `SYSTEM=doorpush FRAMES=800 tools/vectors-run.sh`); the
  dot-check doors' OnObjects skip (box and blocker transforms are engine).

- Vectors: `data/vector-probes/doors.toml` + `data/scenarios/doors.txt` (wood door with closer and
  knocker, metal door whose closer has a child, top-tier, garage, high gate, shutter, bar doors,
  apartment door; `server.stability false`); capture `SYSTEM=doors FRAMES=800 tools/vectors-run.sh`;
  `cargo test -p rsf-deploy --test vectors`: 77 pass, 1 skip (an OnFlagsChanged whose direct
  callees are the nav gates' `IsNpcOpenable`, engine).
- World check (2026-11-11, lockstep, `rsf.end` at 800): every scenario door's flags (closer
  auto-close, the re-arming closer's door left open, ForceOpenNPCDoor's close 5 s later,
  SetLocked), `door`, `apartmentDoor` and `entitySlots` equal vanilla's; monument doors' loaded
  `door` messages too. Differ: two monument doors vanilla's DoorManipulators open (IO not ported
  for manipulators; also before), the apartment door's `decayEntity`/`stabilityEntity` (ours builds
  them only for constructions), a closer-child's network group, spawn height ulps.
- Deferred: wounded opens (`Server_NotifyWoundedOpen`/`CheckTimedOutPlayers`: crawlers never
  open), GestureDoor delayed open/kick, LegacyShelterDoor/DoorOneWayHandOpen/SmallRamp overrides,
  ApartmentDoor.BreakIn, DoSimpleUpgrade, nav gates/links/NPC trigger boxes, SmallRamp's push boxes,
  collider roots (ours: baked colliders), disabled-explosive reparenting, room occlusion,
  CanBeReskinned, OnPickedUp manipulators.

## Not ported / deviations

Door: see § Doors (deferred); the leaf's open pose (no collider while open),
`BuildingDecayTouch` (stamped only). Locks: the lock's world pose (its anchor bone),
reskins, `DisplayingBoxStorage` updates, door group members for cupboard upkeep
(`RefreshDoorGroupMembers`). Deployer: `DoDeploy_Regular`. Storage: swaps into an oven slot,
item filters/blacklists of other containers, `PickupVolume`s (not baked), entity `ItemOwnership`
carried into the picked-up item, deployable corpses (`spawnDeployableCorpseOnDeath`, corpse bags
`Reserved14`). Bags: teams/friends/clans (`bagassignmode` is 0), word filter, static respawn
areas, tutorial bags, mobile/deep-sea, `clearHostile`, nexus, the relationship manager update.
Ovens: fire mods, splash, NPC fire manager, the work queue's ms budget
(`server.ovencookbudgetms`; one oven per frame suffices), `ElectricFurnaceIO`'s
`UpdateHasPower` → Start/StopCooking (no IO node in rsf-io), ModularCarOven,
CookingWorkbenchBbq's own rules (it runs as a BaseOven). A product that does not fit drops at the container's
`dropPosition` with that vector as velocity (`loot::drop_point`). Deployables other than the door have no baked colliders
(the physics bake's prefixes exclude `assets/prefabs/deployable/`).

## What the big real-client recording must contain (W1)

On local vanilla 26139947, two accounts (second: real or headless client), both captured:

1. A wooden door in a doorway: open, close quickly (inside the busy window), close; knock twice
   fast; walk through the open doorway and into the closed door (collider timing).
2. A code lock on that door: set code, lock/unlock (`TryLock`/`TryUnlock`), set a guest code;
   the second account: open while locked (denied), a wrong code three times (shock damage,
   `UpdateMetabolism`), the right code, the guest code; ideally 6+ wrong codes for the warning
   toast; the owner takes the lock off (`RPC_TakeLock`).
3. A key lock on a door: craft a key from it, hand the key to the second account (drop/pickup or
   a box), open with it; lock/unlock.
4. A small and a large box: deploy, loot, deposit/withdraw (incl. shift-click), put a code lock on
   one and have the second account try to loot it; hammer pickup full (error toast) and empty.
5. A tool cupboard with a code lock: the second account tries to authorize.
6. A sleeping bag and a bed: the bag-limit toast on placing, rename, the snapshot to both
   accounts, die (F1 `kill`) and look at the death screen before 300 s / 120 s, wait and respawn
   at each, respawn options afterwards, assign a bag to the second account, unassign one from the
   death screen, destroy one.
7. A furnace: wood + metal ore (and sulfur ore), turn on, watch ≥ 40 s with the loot panel open
   (UpdateLoot cadence, item flags, temperature, `EntityFlags`), let the wood run out; a campfire
   with raw meat until cooked and then burnt (move cooked back into the input slot), turn it
   off/on; try putting fragments into an output slot by hand; pick up an empty furnace.

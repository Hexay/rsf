# rsf-server — M2 W5: the gather loop, enforced

M2 workstream W5 (docs/design/M2.md): physics in the server, spawn populations, the melee
`PlayerAttack` path with vanilla's validation, gathering, pickups and loot. Vanilla citations are
build 25902425 (`out/decomp/25902425/src/`, same layouts as staging 25675327). Every port carries
`/// port: Type.Method`.

## Data (truth dump + collider bake)

- `tools/truth` `ComponentDump` → `components.json`: per entity prefab `BaseEntity.bounds`,
  `networkRange`, `ResourceDispenser` (gather type, `containedItems`, `finishBonus`,
  `maxDestroyFractionForFinishBonus`), `Spawnable`, the `DecorComponent` / `TreeMarkerData` /
  `StagedDestructionEntityInfo` prefab attributes, an `OreHotSpot`'s root `SphereCollider`
  radius, and `ResourceGatherItemConfig` (hotspot-bypass tools). `truth::components` reads it.
- `truth::fields` types the entities.json fields the loop reads (BaseMelee `gathering`,
  `maxDistance`, `repeatDelay`, `deployDelay`, `damageTypes`, `strikeFX`; resource, collectible,
  storage fields); `truth::protection` (protection.json), `truth::loot` (loot.json LootSpawn
  trees), `truth::spawns` (spawns.json), the effect dictionary (prefabs.json
  `effectCategories`). A missing file is a startup error.
- `rsf-physics bake --entity-prefixes …` adds runtime entity prefabs (autospawn, radtown, player,
  burlap sack) to `colliders.bin`; the static world is unchanged.

## Physics (`physics/`, `entity/colliders.rs`)

`+rsf.colliders <path>` (default `out/physics/25675327/colliders.bin`; `none` = terrain only)
over the `.map`; a missing library fails startup. Every restored root entity and every spawned
one gets its prefab colliders as dynamic colliders owned by its net id (`GamePhysics.Verify`'s
ignore entity); players get theirs at respawn and follow each validated move; kill removes them.
Resource/bush entities carry their decor scale (`EntityScale`, ResourceEntity.InitShared:
`DecorScale` from the position seed; not networked) — it scales their colliders, bounds and the
TreeManager billboard.

## Movement AntiHack (`entity/antihack.rs`)

rsf-antihack (docs/antihack/ANTIHACK.md) is in the tick path: a tick's position goes through
`receive_tick` (rejections force `ForcePositionToParentOffset`), every frame `finalize` makes a
valid move the server position (broadcast, group move, tick history, colliders) and sends its
forces; `terrain_check` every 64th frame (the kill waits for a health model); violation levels
kick through `PendingKicks`. Admin exemption (`ShouldIgnore`) is not modelled. `teleportpos`
(`conn/console.rs`, auth level ≥ 1 via `+moderatorid`) is `BasePlayer.Teleport`.

## Melee (`melee/`, `entity/attack.rs`, `entity/tick_history.rs`, `entity/bounds.rs`)

`PlayerAttack` on a held entity: guard `IsActiveItem`; `VerifyClientAttack` (owner, alive,
awake, `desyncTimeRaw` ≤ `antihack.maxdesync` 0.8, item present and unbroken, no attack
cooldown); the proto (decode failure kicks "RPC Error in PlayerAttack"); NaN check; then the
`melee_protection` 5 block (BaseMelee.cs:597-806): target distance to its world bounds within
`AntiHackPadding + dt × velocity`; player targets' tick-history distance; the initiator's
tick-history distance within `padding + 1.5 × maxDistance`; the five eye→hit line-of-sight
segments (mask `MeleeLineOfSightCheck | Terrain | Vehicle_Large`, 1 cm backtracking); the
real-position LOS to the target's closest bounds point (0.2 m forgiveness, ≤ 1.3 m); player LOS;
the `OverlapSphereHasEntity` collider check (0.05 m, `Layers.Client.Melee`) for non-resource
entities. Failures drop the attack (penalty 0, as vanilla). Attack clock: `CalculateCooldownTime`
with vanilla's tolerance, `deployDelay × 0.9` on every SetHeld, `repeatDelay` after a hit.
`DoAttackShared`: damage types, `CanGather`, the target's `OnAttacked`, `ImpactEffect` (effect
dictionary particle + decal + the weapon's strike effect, `IsLegalPlacement`), tool condition
(`UpdateItemCondition`; gathering costs `conditionLost` instead) and the cooldown.
Torches (`entity/torch.rs`, `melee::toggle_light`): `ToggleableLightWeapon.Ignite`/`Extinguish`
(IsActiveItem, CanInteract) → `TorchWeapon.SetIsOn` (On + OnFire, `UseFuel` 1/12 condition a
second); a lit torch adds 1 Heat (`GetAttackStats` → the additive `fire` impact effect), costs 7
condition a hit and strikes with `litStrikeFX` when set; holstering puts it out and, unlike other
weapons, starts no deploy cooldown (the override skips `AttackEntity.OnHeldChanged`).
`Hammer.DoAttackShared`: no damage, impact effects without the entity decal, the cooldown;
`DoRepair` is a TODO (loot containers have `repair.enabled` false). `Handcuffs.DoAttackShared`:
nothing but `SV_HandcuffVictim` (TODO: restraints) — no damage, effects or cooldown.

## Gathering (`gather/`)

`ResourceDispenser` with Mono's float rule (wide, narrowed at stores): per hit `gatherDamage ×
gatherScale`, `f = round_even(startCounts × min(dmg, health)/maxHealth)`, waste `f ×
destroyFraction × 2`, the end-of-node rescale and the `f < 1` coin; the health drop applied back
as one Generic hit; the finish bonus when emptied with `destroyFraction <
maxDestroyFractionForFinishBonus`. Under `+rsf.pins` the `f < 1` coin is the recording's: won iff
vanilla's `note.inv` for that same action holds exactly 1 of the item (`gather::pins::ActionGives`), and
`GiveResources`' random start index lands on the item those gives name (corpses, multi-item
ores; the draw is still taken). `BasePlayer.GiveItem` → `note.inv` / drop at the eyes. A corpse
spawned or restored outside a death (`entity.spawn boar.corpse`) gets its dispenser in
`lifecycle::server_init` (`animal::corpse::server_init`); a tree spawned after load joins
`TreeManager` and sends `CLIENT_TreeSpawned` (`entity::tree_spawn`).
`TreeEntity`: TreeMarkerData X markers (networked `TreeMarker`), marker hits ×(1 + 0.125·level),
crack sounds, birds (`SeedRandom`), `TreeFall` + kill 2.5 s later; tree additions
(`gather::tree_addition`: oak_b/c/e's natural beehive drawn at `ServerInit`, unsaved, `Die()`d
with the tree, its `OnDied` spawns a bee swarm — `BeeSwarmAI` not ported; a replay's are pinned
unsaved world entities, linked to their tree by spawn point at startup). `OreResourceEntity`: the
hotspot minigame (first hit counts as a hotspot hit, the next spot on the same ray 0.25 s later,
then turned sideways; hits within 1.5 × 0.15 m chain ×1.5…×3), `PlayBonusLevelSound`,
`bonus_fail`; `StagedResourceEntity` stages networked with health. Hotspot-bypass tools
(`ResourceGatherItemConfig`: chainsaw on trees ×≤1.667, jackhammer on ore ×≤1.4, and their
redirects; `truth::gather_items`, `gather::bypass`): every gathering hit is a bonus hit — trees
send `HotspotHit` at the hit point and spawn no marker, ores chain `bonusesKilled`. Yield
modifiers (`gather::yield_bonus`, `modifiers`): `CalculateGatherBonus` adds the gatherer's
`Wood_Yield` / `Ore_Yield` / `Harvesting` share (fractions carried per type) to each give and
finish bonus; no softcore `gather_rate`. Combat entities
(`combat/hurt.rs`): protection, `HitNotify`, `Client_SetJustAttacked`, death; loot containers
drop their contents (`DropUtil.DropItems`) and gib.

## Pickups and loot (`loot/`, `entity/guards.rs`)

`CollectibleEntity.Pickup` (MaxDistance 3 from the eyes to the bounds; `CanInteract`; each
`itemList` entry given, pickup effect, `RandomItemDispenser.DistributeItems` — worm/grub chances,
pinned like the coin —, kill) and `PickupEat` (the same, a Food item with an `ItemModConsume`
eaten instead: `item_mod::consume_loose`), `WorldItem.Pickup` (IsVisible 3; PickupSound,
given as PickedUp, the gesture signal), `StorageContainer.RPC_OpenLoot` (IsVisibleTwoWay 3;
`isLootable`; `RPC_OpenLootPanel`, `UpdateLoot`, the Open flag, `PlayerLoot.Check` 3 m, close on
`inventory.endloot`, `destroyOnEmpty` gib) and taking items out through `MoveItem`. Loot
containers keep their saved contents; new ones roll `LootSpawn` (era lists and empty categories filtered as
`EnsureFilterUpdated`/`FillLoot` do for server era `None`: `truth::loot`). Every world
item sends `WorldItem.SendItemUpdate` (RPC `UpdateItem`) 0.1 s after it is created.
`RandomItemDispenser` is a prefab attribute: `tools/truth` dumps it into components.json from now
on; 26139947's dump predates that, so its entries were added from the server bundles
(`rsf-assets-scan --prefab`, marked `"$source": "rsf-assets-scan"`; chances print to 3 decimals).
Delayed calls (`entity::invoke`, run by `schedule::invokes`): tree kill/bonus game, ore bonus
respawn, staged-network update, `SendItemUpdate`, `UseFuel`, `MiningQuarry.ProcessResources`.
Hackable crates (`loot/hackable.rs`, restored from the save like any loot container):
`RPC_Hack` (IsVisible 3) → `StartHacking` (Reserved1, `UpdateHackProgress(0, 900)`), the 1 s
`HackProgress` invoke (`hackSeconds`, `UpdateHackProgress` to the group, Reserved3 + lootable past
900), `RefreshDecay`, disk `hackableLockedCrate`; a replay snaps the invoke to vanilla's runs
(`rsf.pins` `hack_ticks`). Not ported: land check, laptop hits, the looted flag/marker kill.

## Quarries (`deployable/quarry/`)

`MiningQuarry` (miningquarry_static, pumpjack-static, the deployed mining_quarry and
mining.pumpjack; fields `truth::quarry`); the deposit and tick logic is engine-free in rsf-deploy
`quarry`. ServerInit: BaseResourceExtractor's `SurveyCrater` kill within 3 m, then a static
quarry's own deposit (`UpdateStaticDeposit`'s fixed table per `staticType`, then crude oil / low
grade; `canExtractSolid/Liquid` pick), else its 20 m cell's `ResourceDepositManager` deposit
(`GetOrCreate`: `CreateFromPosition` seeded by the cell and `World.Seed + World.Salt`, salt =
`server.salt`, default 1; biome/topology rolls for oil, metal, sulfur, HQM; shared by every
extractor in the cell, never saved; vanilla never depletes `amount`), the three children
from children.json (switch, hopper, fuel storage; restored quarries get them in
`children::restored`, ids set aside in a live window), the fuel storage's diesel-only
`CanAcceptItem`, `EngineSwitch.StartEngine/StopEngine` (MaxDistance 3) → `FuelCheck` (one
`diesel_barrel` = `workPerFuel`) → `SetOn` (`On` on quarry and switch, `ProcessResources`
repeating every `processRate`: `workToAdd` onto each entry, whole `workNeeded`s into the hopper,
a full hopper stops it). Disk `miningQuarry {extractor, staticType}` (network form strips it);
`PostServerLoad` restarts a running engine (not in a replayed window). Tests: `tests/quarry.rs`.
Vanilla check (2026-11-13): data/scenarios/quarry.txt (small map: eight deployed quarries, three
pump jacks, static quarries of every `staticType`, a static pump jack) →
`SYSTEM=quarry FRAMES=2400 tools/vectors-run.sh` → `MiningQuarry.ProcessResources` /
`FuelCheck` vectors pass in `task vectors` (rsf-deploy); `tests::quarry_vanilla` (ignored, needs
out/m2-26139947) redraws every deployed quarry's deposit from the map bit for bit
(`scan` there lists candidate spots).
Survey charges (`quarry/survey.rs`, rsf-deploy `quarry::survey`): `SurveyCharge.Explode` = the
blast, then (dry, cell not surveyed in the last 10 s of `realtimeSinceStartup` — ours: sim
seconds —, terrain within 0.3 m under it, no `SurveyCrater` within 10 m) per solid entry with
≥ 1000 left `Clamp(CeilToInt(25 / workNeeded), 0, 5)` one-item drops (aim cone 20°, 5–10 m/s,
`Random.rotation` twice: 11 draws a piece) and a `survey_crater` at the ground hit (the oil crater
is unreachable in vanilla); `SurveyCrater.ServerInit` kills it after 1800 s. Vanilla check:
data/scenarios/survey.txt → `SYSTEM=survey FRAMES=1400 tools/vectors-run.sh` →
`tests::survey_vanilla` (ignored, needs out/m2-26139947): 8/8 blasts draw as vanilla. A deployed
quarry only places on a crater (`Socket_Specific` → `survey_crater/sockets/snapto`).
Not ported: softcore `gather_rate` (in the tick, untested), the running phase of a quarry in a
window save. Botfarm repro of a placed quarry: `data/repro/quarry.txt`, not yet placing
(research/gatherfarm-handover.md).

## Spawn populations (`spawn/`, `populate/`)

`spawn` is the pure SpawnHandler port (filters over the map's topology/biome/splat, ByteQuadtree
sampling, 20 m density cells, placement ray/sphere casts, clusters, attempts); `populate` runs
it: the save's spawnables counted, `EnforceLimits`, no initial fill after a save (as vanilla),
then a `SpawnTick` every 60 s. Only populations whose prefabs are simulated types
(`ResourceEntity`, `BushEntity`, `CollectibleEntity`, `LootContainer`) run: 75 run, 35
skipped on 1000/12345 (`RUST_LOG=rsf_server::populate=debug` lists them) — animals (17), vehicles
(Bike, RHIB, Rowboat, Horse, Minicopter, ModularCar, ScrapHeli, HAB), NPCs (Murderer, Scarecrow,
Zombie), junk piles / dive sites, the Halloween/Xmas dungeons, MetalDetectorSource.

## Verification (2026-10-19, staging 25675327, 1000/12345 + `out/m2/…12345.289.sav`)

Linux: `task capdiff:gather` needs pwsh and the Windows-era `out/tap/w5-vanilla`, neither on the
devbox; use the gather repro instead (`BOTFARM_REPRO_RUN=<run> botfarm repro run
data/repro/gather.txt --reset`, docs/net/REPRO.md).

Script (`rsf-client --gather`, moderator, `--start -43.5,0,-31.0 --tree 2230 --ore 1635
--swings 4`): pick up hemp, 4 rock swings at Douglas fir 2230, 4 at stone ore 1635. Vanilla
reference `out/tap/w5-vanilla` (identity `rsf-w5`, ports 28995-28997, removed after); ours
`out/capdiff-w5`. `note.inv` per action, identical on both:

| action | vanilla | ours |
|---|---|---|
| hemp pickup | cloth 10, seed.hemp 1 | same |
| tree swings 1-4 | wood 5, 5, 5, 5 | same |
| ore swings 1-4 | stones 11 (first hit = hotspot ×1.5), 8 (bonus_fail), 8, 8 | same |

Per-hit traffic matches: PlayerAttack → CL_Punch → `note.inv` → impact + decal + strike Effects →
UpdatedItemContainer; the ore's first hit spawns the hotspot, `bonus_hit`,
PlayBonusLevelSound, and destroys it. capdiff: CLEAN (docs/net/CAPDIFF.md). Unit tests with the
vanilla numbers: `tests/gather.rs`.

## Open

- Vanilla rejects the tick in flight after a teleport (`ForcePositionToParentOffset` right after
  `ForcePositionTo`); ours accepts it — timing of AntiHack's stale-tick check.
- Admin exemptions (`AntiHack.ShouldIgnore`), terrain-kill (no health model for falls), metabolism
  (eating applies no `ItemModConsumable.effects`), `BaseCombatEntity.DoRepair`.
- Loot: other server eras and game-mode weights in `LootSpawn`, no container refresh; `DropUtil` velocity physics is static.
- Skipped populations wait on their entity types.
- Gather repro (`data/repro/gather.txt`): repro-gf9 r3 0/85, repro-gf11 r1 1/87 (a bandit
  sentry's `Client_SetJustAttacked` on another entity). The pickaxe CooldownHacks were
  `desyncTimeRaw`: vanilla caches it in ServerCycle (`attack::cache_desync`), after the frame's
  RPCs, so an attack in a Tick's frame reads the previous frame's ~0.025 s (probe:
  `data/probes-cooldown.toml`). A console-spawned animal corpse now saves `corpse {}` as
  BaseCorpse.Save does. Corpses: vanilla's ragdoll settles (pos/rot move),
  ours stays at the spawn pose. Excavator: unported. Softcore `gather_rate`: untested.

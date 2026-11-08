# Building privilege, upkeep and decay (M4 W1)

`crates/rsf-server/src/privilege/`: the tool cupboard (`BuildingPrivlidge`), privilege lookups and
the building-blocked checks, upkeep paid from the cupboard, `DecayEntity` decay. Decisions:
docs/design/M4.md. Citations: build 26139947 (`out/decomp/26139947/src/Assembly-CSharp/`):
BuildingPrivlidge.cs, DecayEntity.cs, Decay.cs (+ BuildingBlockDecay, BuildingGradeDecay,
DeployableDecay, Upkeep), ConVar/Decay.cs, BuildingManager.cs, ServerBuildingManager.cs,
BaseEntity.cs (`GetBuildingPrivilege(OBB)`, `IsOutside`), BasePlayer.cs (`CanBuild`,
`IsBuildingBlocked`, `IsBuildingAuthed`, `CanPlaceBuildingPrivilege`), Construction.cs,
Planner.cs, BuildingProximity.cs, BuildingBlock.cs, ItemModDeployable.cs.

## Data

| Source | What | Read by |
|---|---|---|
| `<rsf.truth>/decay.json` | per prefab: the first `Decay` attribute (`BuildingBlockDecay`, `BuildingGradeDecay.decayGrade`, `DeployableDecay` delay/duration/tick override/indoors/heal rate) and `Upkeep` (multiplier, high wall); `SprayDecay`/`BoatBuildingBlockDecay` are dropped (never decay) | `defs::DecayDefs` (`Truth::decay`; a missing file is a startup error) |
| entities.json `repair.itemTarget` | `BuildCost` of a non-block (its blueprint's ingredients / `amountToCreate`) | `truth::fields::Fields::repair_item` |
| convars | every `decay.*` but the upgrade ones: `tick`, `scale`, `upkeep`, `upkeep_period_minutes`, delays/durations per grade, brackets, group tiers, `high_wall_upkeep`, … (convars.json defaults) | `ServerConfig::upkeep` (`UpkeepConvars`) |

## Cupboard (`cupboard.rs`, `rpc.rs`, `save.rs`)

`Privilege` component at `ServerInit` of any `BuildingPrivlidge` prefab: `authorizedPlayers`
(`AuthList`: .NET `HashSet` order — a freed slot is reused first), `recentGroupMembers`, the
group multiplier/count caches, the protected-minutes cache, the `DelayedUpdate` invoke and the
upkeep buffer.

| Vanilla | Port |
|---|---|
| `AddAuthorize(ulong)`, `RemoveSelfAuthorize`, `ClearList` (`IsVisible(3)`, `CanInteract`, `CanAdministrate` = no lock) | `AddPlayer` / `RemovePlayer` (stays in the group window) / `ClearAuthList`, then `SendNetworkUpdate`; a short `AddAuthorize` read kicks "RPC Error in AddAuthorize" |
| `RPC_Rotate` | `CanBuild` + holding a `Hammer`: half turn about up, colliders rebuilt, update, place effect |
| `ItemModDeployable.OnDeployed` | the deployer is authorised (sent with `AttachToBuilding`'s queued update after the spawn snapshot, as vanilla) |
| `RecalculateGroupUpkeep` / `CalculateGroupUpkeepMultiplier` | prune (window, history max), tiers; a change queues `DelayedUpdate` |
| `AddDelayedUpdate` / `DelayedUpdate` | 1 s after an auth/group change, `Building.Dirty` (decay entity added/removed, `ChangeGrade`) or an inventory change (contents fingerprint): protected minutes marked dirty + `SendNetworkUpdate` |
| `Save` (network) | `upkeepPeriodMinutes`/`protectedMinutes` ÷ `decay.scale` (> 0.01), `costFraction`, `doorCostFraction`, `clientAuthed` (the viewer), `clientAnyAuthed`, group multiplier/count, `users` only for an authed viewer. `PlayerNameID` pool: a fresh one has no `username`, a pooled one `""` (`NameIdPool`) — vanilla's first list omits the field, later ones send `""` |

Vanilla session 2 (`2026-10-24-vanilla-build-realclient-2`, decoded with a throwaway script):
the TC's spawn snapshot (no users), +0.044 s `users [{userid}]` (no username), +1 s the delayed
update `users [{username "", userid}]`, `costFraction`/`doorCostFraction` 0.1, period 1440,
multiplier 1, auth count 1; later updates follow each building change; after the deposit
`protectedMinutes 8313.6`.

## Lookups (`lookup.rs`)

`privilege_at(obb, exclude)` = `BaseEntity.GetBuildingPrivilege(OBB)`: `Vis.Entities(position,
16 + |extents|, Construction)` building blocks, the oldest (lowest net id) within 16 m
(`OBB.Distance`, GJK) whose building has a dominating cupboard (`GetDominatingBuildingPrivilege`:
oldest). Uncached on the server. `CanBuild` / `IsBuildingBlocked` / `IsBuildingAuthed` /
`CanPlaceBuildingPrivilege` of the player at its own bounds or a given pose; no vehicle or entity
privileges exist. No player flag carries privilege in this build (the client computes building
blocked itself).

| Check | Where |
|---|---|
| `Planner.DoPlace`: `!canBypassBuildingPermission && !CanBuild()` → toast `error_buildpermission` | `planner.rs` |
| `UpdatePlacement`: `CanBuild` first; after proximity `isBuildingPrivilege && !CanPlaceBuildingPrivilege` → `error_stackprivilege`; `IsBuildingBlocked(pose, bounds)` → `error_buildpermission`; `target.buildingBlocked` | `placement.rs` |
| `BuildingProximity.Check` connections: unauthorised cupboard → "Cannot attach to unauthorized building" (translated string, no token); two cupboard buildings → `error_connecttwobuildings` | `proximity.rs` |
| `HasUpgradePrivilege` / `HasRotationPrivilege`: not building-blocked | `hammer.rs` |
| `HasDemolishPrivilege` = `IsBuildingAuthed` (no cupboard → refused; closes M3's deviation) | `demolish.rs` |

## Upkeep (`upkeep.rs`, `pay.rs`)

`CalculateTaxRate` (brackets 15/50/125 blocks at 10/15/20/33.3 %, averaged; the door branch
reuses bracket 1 past the second, as vanilla), × group multiplier = `costFraction`. Per decay
entity with `Upkeep`: `BuildCost` (block: its grade's `CostToBuild()`; else the repair item's
blueprint) `Resources` items × `upkeepMultiplier` × fraction (high walls `high_wall_upkeep` ×
group) / craft amount → `CalculateUpkeepCostAmounts` (one period). `CalculateProtectedMinutes`:
the scarcest resource's `have / cost × period` (0 if any is missing or nothing costs).
`PurchaseUpkeepTime(entity, dt)`: the entity's share of `dt` is owed to the buffer whether or not
it is affordable; whole items are `Take`n and used (`ApplyUpkeepPayment`); returns `dt` iff the
inventory covered it.

## Decay (`decay.rs`, `cycle.rs`, `outside.rs`)

`DecayState` (decay/upkeep timers, last tick, variance) at `ServerInit` of placed decay entities.
`cycle` = `ServerBuildingManager.Cycle`: 5 `DecayTick`s a frame over the buildings' members and 5
over building-less decay entities, once per 240 fps frame (a packet's extra step runs none),
the stop index re-ticked next frame (Inbound, after
stability). `DecayTick` acts once `decay.tick` (or the deployable's override) has passed;
`OnDecay`: `num = Δt × decay.scale`; with `decay.upkeep` the upkeep timer grows by `num` and,
above 0, buys `max(timer, 600)` s from `GetBuildingPrivilege` (a block: its building's cupboard
only; others fall back to the nearest privilege); still under 1 → heal (`Δt / duration ×
healScale × max`, if hurt and not attacked for 600 s); else timer = 1, decay timer += `num`, past
the grade's delay → `Hurt(num / duration × MaxHealth × (inside ? upkeep_inside_decay_scale : 1) ×
variance, Decay)` through `combat::hurt` (death: storage drops, `Kill(Gib)`). The cupboard's own
tick first recalculates group upkeep, follows its nearby block's building or is gibbed without
one, and `EnsurePrimary` (a non-dominating cupboard is gibbed). `IsOutside`: a block's five rays
from `decay.outside_test_range`; others a linecast down from 100 m.

## Deviations / not ported

`decayVariance` hashes the net id instead of `Random.Range(0.95, 1)` (keeps the shared RNG's
replayed draws); restored save entities without placement state never decay; with a
recording's clocks, restored entities decay only on vanilla's recorded `OnDecay` runs (their
`lastDecayTick` is not saved; docs/server/PERSISTENCE.md § Disk form); code locks
(`CanAdministrate`, door-lock group members), `PurchaseAntiGriefTime` on cupboard death,
softcore raid flags / invisible auth / corpse auth transfer, high walls' re-attach, max auth
capacity (game modes), `DecayPoint`s (only with `decay.upkeep` off; no prefab has them), the
`decay.*` console commands, `HasParent` beyond restored records' parents, restricted network groups. The
protected-minutes cache refreshes for cupboards about to send an update (Save is `&World`).
`combat::hurt` now sets `lastAttackedTime` only for attacks (`IsConsideredAnAttack`: not
Decay/Collision), so decay damage doesn't block healing or upgrades.

## Tests

`tests::privilege` (fixture `tests/data/privilege_fixture.json`: the 26139947 cupboard's
construction + bake records): the deployer authorised (spawn snapshot without users, then
`users [7]` without username, the delayed update with `""`), add/remove-self/clear and the
list's order and group count, building blocked (wall refused with the toast, upgrade and
demolish refused) until authorised, demolish needs a cupboard, a second cupboard refused
(`error_stackprivilege`). `tests::decay`: brackets (2 → 0.1, 20 → 0.1125, 60 → 0.1375) and
group multipliers (5 → 1.02, 12 → 1.2, 100 → 3), two twig blocks cost 10 wood/day and 100 wood
protect 14400 min (and the snapshot's `protectedMinutes` after the deposit), decay damage per
tick for twig/wood/stone (`Δt × scale / duration × max × variance`), upkeep at a 1-minute period
paying 50 wood per 600 s and decay starting once unpaid.

Replays (2026-10-24): `task replay:new N=1` 0/144 and `N=2 MODS=76561199362959075` 0/116
differ, unchanged; session 2's cupboard now sends vanilla's update sequence (spawn, deployer
without username, delayed update +1.04 s, one per building change, the loot-panel flag) and the
`update(target)` allow-list entry for its own updates is gone. Its post-deposit
`protectedMinutes` is 8313.6006 against vanilla's 8313.5996 (one f32 ulp: summation precision,
open).

## Vanilla oracle session (to record)

Server convars: `decay.tick 5`, `decay.scale 100` (or `decay.upkeep_period_minutes 10` for
cheap visible upkeep). Do: place a twig foundation and a wall without a cupboard (watch decay
damage), place a TC on the foundation, deposit some wood, upgrade a block, wait for upkeep to be
paid (TC inventory `note`/loot updates), authorise/deauthorise/clear (also `AddAuthorize` of a
second account if possible), try to build while deauthorised (toast), demolish with and without
auth, let the wood run out and watch decay resume, place a second TC nearby (stack toast).

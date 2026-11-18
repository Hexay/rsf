# Oxide plugin host: handover (2026-11-18, fix-plugins36, plugins38 pass)

Branch `fix-plugins36` (from fix-plugins35-pin d9269a8e), worktree `/srv/agents/work/rf-plugins5`.
**ABI 18, unchanged** (new hooks by name). **Stand-in changed** (`dotnet/Standin/Impl/OxideHooks.cs`:
Item.MaxStackable fires OnMaxStackable as the Oxide-patched vanilla does) and RsfHost changed
(`WorldHooks.cs`: entity-less triggers): the merge needs `task standin plugins:build` from the merged
tree before the plugin test. Branch builds: `out/plugins38/{standin,host,host-counts,bin}`.
Checks (`out/plugins38/test.sh`, merged with master aa6a7bd2): plugins server test, gate clippy
set, rsf-plugins / rsf-deploy tests, porttags lint; plus `tests::items::`. Filtered regress (8
item/drop/loot/rad entries) pass; dropmove-eggs-s35 452>451 on the pre-merge binary only, 451
twice `--fresh` on the merged one.

## Done in this pass

- Reference re-measured with breakdowns (`out/oxide-ref/run2`): the counts patch now also writes
  `hook-counts.tsv.detail` (per first-two-arg types, and callers for `$RSF_HOOK_CALLERS`).
  Findings: OnEntityEnter/Leave and CanEntityBeTargeted are NPC-driven on the reference (scene
  NPCs entering monument TriggerRadiation / TriggerNoRespawnZone, outpost NPCs entering the
  NPCAutoTurrets' TargetTrigger and the safe zone; CanEntityBeTargeted is TruePVE calling it from
  its OnEntityEnter). OnMaxStackable is mostly DroppedItem.OnCollision (1960), Item.CanStack (807),
  GetIdealPickupContainer (383), GiveItem's MoveToContainer (367), loot spawns (346), AddFuel (186)
  and plugins' own `item.MaxStackable()` (ChestStackMultiplier's OnItemDropped, ~266).
- Goal 1: `plugins::zone_hooks` (per physics step, only while subscribed): monument TriggerRadiation
  (players and NPCs by position, `radiation::contents`) and TriggerSafeZone (collider overlap,
  `safe_zone_trigger::overlaps`); host makes one trigger GameObject per kind and zone.
- Goal 2: OnMaxStackable per call: gates count each question's uses (`Gate::take_max_seen`) and
  `stack_hooks::repeat_max` fires the settled run's repeats; CanStackItem the same in
  `settle_accept`. New sites: Item.CanStack inside MoveToContainer (gated), GetIdealPickupContainer
  (loose item, `Gate::max_stack_loose`), a world item's collision enter
  (`stack_hooks::world_item_collided`, `ItemBody::touching`), plugin calls (stand-in).
- Goal 3: OnPlayerColliderEnable for spawned player-type NPCs (`npc::spawn::spawned`) and NPCs
  present at plugin boot (`hooks::spawned_before_boot`).
- Goal 4: bigmap truth staged: `out/truth-stage/plugins38/` (2026/2000 from the bigmap .sav, private
  reflinked install `out/plugins38/vanilla`, mod `out/plugins38/truth-bin`; 51 files, 0 errors).
  The soak uses `out/plugins38/truth` = `out/plugins24/truth`'s links with `spawngroups.json` and
  `mapentities.json` pointed at the stage. Nothing written to shared `out/truth`.
- Soak tool: `RSF_SOAK_SERVER_ARGS` (extra server args, e.g. `+rsf.lockstep 0.03125`).

## Results

Counted soaks vs reference (ref run1 / run2 = bot noise between two vanilla runs):

| hook | ref1 | ref2 | plugins37 | s1 real-time | s3 lockstep |
|---|---|---|---|---|---|
| OnEntityEnter | 218 | 110 | 5 | 3 | 11 |
| OnEntityLeave | 100 | 23 | 2 | 2 | 5 |
| CanEntityBeTargeted | 55 | 54 | 1 | 0 | 5 |
| OnMaxStackable | 4610 | 4621 | 138 | 772 | 736 |
| OnLootSpawn | 1178 | 1133 | 0 | 818 | 329 |
| OnPlayerColliderEnable | 185 | 178 | 17 | 46 | 151 |
| CanStackItem | 830 | 941 | 131 | 176 | 204 |

s3 predates only the boot-NPC collider fire (`spawned_before_boot`; not re-soaked). Errors: StackSizeController Unload NRE + unity (also on the reference);
one QuickSort OnLootEntity NRE in s2.

## Next

- **Scene NPCs only spawn under lockstep** (`determinism::start` installs the spawn-group invokes
  and ticks): real-time servers get no ScientistNPC/TunnelDweller etc. With `+rsf.lockstep` the
  soak's NPC spawns match the reference (Scientist 17/15, TunnelDweller 84/76). A server decision.
- Restored NPCs (outpost shopkeepers, vendors) have no capsule: `entity::saved::spawn` adds
  colliders before `npc::spawn::restored` marks `Npc` (TODO there). Blocks their safe-zone and
  turret-trigger enters (ref 13 + 54) and CanEntityBeTargeted. Fixing moves physics: regress it.
- NPC radiation enters (ref 29) still 0: the zone debug line (`rsf_server::plugins::zone_hooks`)
  never fired in s3; suspect the scientists' zones are created prefabs' triggers
  (`radiation::PrefabTriggers`, not in `RadiationZones`) — check scientist positions vs zones.
- OnLootSpawn varies with when plugins finish loading: boot-time loot spawns before subscription
  are missed (s3: no FreeableLootContainer). Vanilla's Oxide loads before SaveRestore.Load.
- OnMaxStackable rest: drop volume (ref drops 266 vs ours 3: GenerateScrap overflow under a
  plugin's PopulateLoot Harmony patch, plugin GiveItem overflows), AddItem (AddFuel), loot spawns
  (no owner entity yet), IsFull/HasPartialStack.
- Measured gaps: OnItemRemovedFromContainer 4073/574, OnItemAddedToContainer 8378/4079, OnTick
  2580/478 (rate), OnPlayerSetInfo 27/0, OnPlayerKicked 13/0, OnServerInformationUpdated 9/0.
  Trace with `RSF_HOOK_CALLERS` on a reference run.
- Unfired by subscribers (`out/plugins32/audit.sh`, 233/352 fired): OnMapMarkerAdded,
  OnSamSiteTarget, OnNpcConversationEnded, OnExcavatorGather (no ports); OnTechTreeNodeUnlock(ed)
  and OnEntityReskin(ned) need the tech tree / reskin ported first.

## Tools

- `out/plugins38/build.sh` (stand-in → `out/plugins38/standin`, host, testmods, sim, plugin-load),
  `bins.sh`, `test.sh [quick]`, `build-counts.sh`, `soak-counts.sh <tag> <host> <bindir>`
  (`TRUTH=` overrides the truth dir) → `out/plugins38/<tag>/hook-counts.tsv{,.detail}`.
- Reference: `tools/oxide-ref/build.sh`, `RUN=out/oxide-ref/runN RSF_HOOK_CALLERS=a,b soak.sh`.

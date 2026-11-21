# rsf-server — M3 W1: crafting

M3 workstream W1 (docs/design/M3.md): `ItemCrafter`'s queue with vanilla timing, cancel and
refunds, ingredient checks, the default blueprints and workbench levels. Research, the tech tree
and blueprint unlocks are deferred. Citations are build 25902425; every port carries
`/// port: Type.Method`.

## Data

- `truth::blueprints` reads `<rsf.truth>/blueprints.json` (`ItemManager.bpList` +
  `defaultBlueprints`; missing → startup error). `Blueprint::ingredients` / `craft_time` /
  `workbench_level` port `GetIngredients` / `GetCraftTime` / `GetWorkbenchLevel` for
  `server.era None` (no game mode: multiplier 1). `GetCraftTime` equals the dump's
  `effectiveCraftTime` for all 662 blueprints (`tests::craft_data`, ignored: needs `out/truth`).
- items.json adds `category`, `isHoldable`/`isUsable` (ItemModEntity / ItemModConsume),
  `isRedirectOf`, `steamDlc` to `ItemDefinition`; entities.json `Workbench.Workbenchlevel`.
- `TriggerWorkbench`'s box: the extractor (`ComponentDump`) now dumps it as a components.json
  `TriggerWorkbench` entry (`center`/`size`/`rotation`, prefab space). Dumps made before that
  fall back to a table read from the client bundles' prefabs (`craft::workbench::known_trigger`;
  deployed tier 1/2/3 ≈ 3.35 × 2.12 × 2.35 m centred 0.8 m in front, static benches smaller).
  Re-run `task truth` to retire the table.

## Commands (`craft/console.rs`, ConVar.Craft)

| command | port |
|---|---|
| `craft.add itemid amount skin fallback attachment` | `Craft.add`: replies "Item not found", "Blueprint not found", "Item is not craftable", "You can't craft this item", the skin/attachment notices, "Couldn't craft!" (last `ReplyWith` wins, sent as ConsoleMessage); with `fallback` tries `min(amount,5)` down to 1 |
| `craft.canceltask uid` | `CancelTask` ("Couldn't cancel task!") |
| `craft.cancel itemid` | `CancelBlueprint` |
| `craft.fasttracktask uid` | `FastTrackTask` (`note.craft_fasttracked`) |

`PlayerBlueprints.CanCraft`: no Steam inventory (a skin or attachment is never owned), the
crafting level ≥ the blueprint's, `HasUnlocked` = `defaultBlueprints` (no tutorial, Steam items,
DLC or researched blueprints). `+craft.instant true`: an admin's task ends 1 s after it starts.

## Queue (`craft/crafter.rs`, `craft/update.rs`, `craft/take.rs`)

- `CanCraft`: ≤ 8 crafting stacks queued (`amount / craftingStackable`, `max(10, stackable)`),
  `1 ≤ amount ≤ craftingStackable`, every ingredient in main + belt (`GetAmount` with redirects;
  conditioned items also `GetOkConditionAmount`).
- `CraftItem`: not asleep; `CollectIngredients` → `ItemContainer.Take` (main then belt, exact
  then redirect matches, larger stacks split with a new uid, broken items skipped); the taken
  items live in the task; `note.craft_add uid itemid amount skin`.
- `ServerUpdate` runs inside `PlayerInventory.ServerUpdate` (the 0.1 s `InventoryUpdate` invoke,
  awake players): a cancelled head → `note.craft_done uid 0` again and dropped; an unstarted head
  → `GetScaledDuration` (bench one level above ×0.5, two ×0.25) → `note.craft_start uid
  duration amount`; a due head → `FinishCrafting`: the item (held entity included,
  `ownership.crafted`, `amountToCreate`), the ingredients of one craft used (vanilla's
  `UseItem(num)` quirk kept), `note.craft_done uid 1 remaining`, `GiveItem` + `note.inv itemid
  amount` (or dropped with `+n`/`-n` toasts); multiples restart per item.
- `CancelTask`: `note.craft_done uid 0`, the remaining taken items `MoveToContainer(main)`
  (stacking), else dropped with `note.inv itemid -n`.
- `CancelAll` on death (`OnDied`, after `StopWounded`: the refunds land in main, so the corpse
  takes them). `SendToOwner` in `PlayerInit`: a rejoining player hears `note.craft_add` for every
  queued task (the queue lives in the save, `persist/player_disk.rs`).
- Not ported: workbench upgrades (speed, surplus, bonus items), skins, `instanceData`,
  `OnVirginSpawn` contents, `CollectedForCrafting` (held/container ingredients), missions,
  achievements, `CancelAll` when a player is looted (`OnStartBeingLooted`).

## Workbench level (`craft/workbench.rs`)

Every entity whose prefab is a `Workbench` (restored from the save or spawned at runtime) has a
trigger box. Each Network run, `update_triggers` overlaps each box with the physics world's
`Server Players` layer (the players' own colliders: the bake has none for the player — its
`playerCollider` is disabled in the prefab — so `colliders::add_colliders` adds the capsule
`EnablePlayerCollider` turns on, sized by `PlayerShape`) — Unity's trigger membership; a change runs
`ForceUpdateWorkbenchFlags`: `currentCraftLevel` (highest bench among the player's triggers that
`IsVisible` from the eyes, cached `Random.Range(0.4, 0.5)` s), `Workbench1..3` player flags and
`RPC_SetActiveWorkbench(bench id)`. Gotcha: only workbench triggers are tracked, so
`BasePlayer.triggers == null` is "no workbench trigger"; and without a metabolism the flags
update only on enter/leave (vanilla also refreshes them every metabolism tick).

## Verification (2026-10-19)

Tests: `tests::craft` (timing, queue, cancel/refund, take order, fallback, replies),
`tests::craft_bench` (bench trigger, flags, RPC, level gate, ×0.5/×0.25), `tests::craft_data`.

`task replay -- --life all` of out/corpus/2026-10-19-vanilla-gather-realclient (5 `craft.add`
in life 2; `console note.craft_*` no longer allow-listed): life 2 went from 19 differing actions
of 139 to 14. The building plan, hammer and wooden spear match vanilla action for action (`note.craft_add`,
`note.craft_start "15"`, `note.craft_done`, `note.inv itemid 1`, UpdatedItemContainer, the held
entity spawn); done notes land within one Network run of vanilla's (our 0.1 s invoke fires on
the 16 Hz Network schedule). With vanilla's runtime world pinned (docs/net/replay/HOW-IT-WORKS.md § How it works (Pins)) the
hemp pickup gives the cloth, and the bandage and burlap gloves match too (task uids included:
they count per crafter, so the earlier 2-uid shift was the two failed crafts).

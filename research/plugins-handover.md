# Oxide plugin host: handover (2026-11-13, fix-plugins14)

Branch `fix-plugins14` (from fix-plugins13 + master), worktree `/srv/agents/work/rf-plugins5`.
ABI stays **12**. Stand-in unchanged. RsfHost changed (`Routing.cs`: DismountPlayer passes `lite`
in `I[0]`): the shared `out/plugins/26139947` needs `task plugins:build` after the merge.
Branch-local host: `out/plugins14/host` (stand-in = out/plugins13/standin); tests: `out/plugins14/t.sh`.
**Truth to install**: `out/truth-staged/plugins14/blueprints.json` → `out/truth/26139947/`
(adds `itemBlueprints`; the existing `blueprints`/`defaultBlueprints` are byte-identical).
Merged copy for the ignored repair test: `RSF_TRUTH=out/truth-staged/plugins14-full`.

## Done on fix-plugins14

- Hammer repair vs vanilla: vector probe `data/vector-probes/repair.toml` + scenario
  `data/scenarios/repair.txt` → `data/vectors/BaseCombatEntity.DoRepair.jsonl` (22 calls),
  `tests/repair_vanilla.rs` (ignored, needs truth with `itemBlueprints`): all 22 bit-exact.
  Fixes: StripComponentRepairCost reads `ItemDefinition.Blueprint` (non-craftable component
  blueprints were missing from the dump: `Blueprints::item_ingredients`), LINQ's double cost sum,
  `health +=` rounded once from double. BUILDING.md § Hammer.
- Repro `data/repro/repair.txt` now reaches DoRepair on vanilla: bots aim melee at the target's
  bounds centre with the hit point on their surface (`fight::swing_at`, truth components.json
  bounds in the bot's `Truth`); `swing` steps 1 s apart (CooldownHack). Every repair step equals
  vanilla (repair → `note.inv` wood -17, repair_full, not-damaged toasts); only the impact
  particle variant (`EffectDictionary.LookupEffect`, a random draw, unpinned) differs.
- DismountPlayer `lite` (`vehicle::dismount::dismount_player_lite`).
- Plugin test (`tests/plugins/spawn.rs`) on the building fixture's content (+ a chair prefab):
  campfire StartCooking/StopCooking, DismountPlayer lite + OnEntityDismounted, OnItemDeployed,
  OnGrowableGather, OnPlayerRespawn's bag form (null keeps, a returned bag replaces),
  OnStructureRepair.
- Replay diff: relayed VoiceData is a key, `voice <bytes>(<speaker role>)` (`events.rs`); it
  found the empty-voice relay (§ Voice keys in regress), fixed.
- Top-200 load check (ABI 12, branch host): 156 load / 149 ok, compile 34, failed 10, crash 0
  (unchanged from fix-plugins11).

## Voice keys in regress

32 of the 166 entries carry VoiceData (botfarm mutation: `in` VoiceData with length 0xFFFFFFFF).
With the new key, 24 moved worse (differ +1…+7): vanilla relays those as **empty** voice
(`NetRead.BytesSegmentWithSize`: over max or past the end reads as an empty segment) while ours
dropped the packet. Ported (`conn/voice.rs` `bytes_segment_with_size`): 31 of 32 back at their
ceilings. combat-kill-s3 75 → 76: one extra `voice 0(other)` at action #1 (ours relays to a
listener vanilla's stale PlayerGrid did not find, § below) — accepted with that reason.

## PlayerGrid staleness after a teleport (not fixed: shared with the heli; main assigns it)

Vanilla's `BasePlayer` grid cell (`PlayerGrid`/`BaseEntity.Query.Server.GetPlayersInSphere`
callers: voice relay `BasePlayer.OnReceivedVoice`'s range query, PatrolHelicopterAI
AddNewTargetsToList) is updated only in `NetworkPositionTick` when a tick changed position/view
angles, and at ServerInit/StopSpectating. An admin `teleportpos` moves the transform without
moving the grid entry, so until the player's next moving tick vanilla still finds it at the old
cell: in repro r1 (voice.txt, fix-plugins13) vanilla relayed nothing to bot 1 (not even its own
voice) right after the rally teleport and at 60 m, ours did. Ours has no grid:
`events::heli::targets::players_in_grid` (used by `conn/voice.rs:54` and `add_new_targets`)
buckets every player by its current `Transform` each call. Fix: keep a per-player grid position
(component) written where ours applies a tick's position change (and at spawn/StopSpectating),
and bucket by that in `players_in_grid`. Affects heli targeting identically.

## Not done / next

- From before: OnPlayerViolation (rsf-antihack env callback), OnItemUse, OnFuelConsume,
  CanAcceptItem/OnItemAdded/Removed; Harmony routes ResourceDispenser.GiveResourceFromItem /
  AssignFinishBonus, Chat.sayImpl / Broadcast, BasePlayer.PlayerInit, SaveRestore.Load /
  DoAutomatedSave; bone children don't follow a moving parent; containers mirrored for
  StorageContainer only; `LootContainer.PopulateLoot`/`SpawnLoot` throw.
- Repair of types with their own DoRepair/BuildCost (`OWN_REPAIR`) still unported; doors can't
  be `rsf.spawn`ed alone in a scenario (need a doorway).

## Tools

- One plugin: `RSF_PLUGIN_LOAD_KEEP=1 target/debug/plugin-load --one <file.cs> --host <dir>`.
- botfarm repro in a worktree needs `target/sim/libsteam_api.so` (copy it from the cargo build
  dir's `steamworks-sys-*/out`; `stage_steam_lib` looks only under `target/sim/build`).
- Vector capture on a private install copy: `SERVER_DIR=…/26139947-oracle-p5 PORT=… TAP_BIN=…
  CAP=100 PER_SHAPE=100 SYSTEM=repair tools/locked.sh vanilla sh tools/vectors-run.sh`.
- Staged truth: `DEST=out/truth-staged/<x> TRUTH_BIN=out/truth-bin/<x> RSF_TRUTH_ONLY=blueprints
  SERVER_DIR=… tools/locked.sh vanilla sh tools/truth-run.sh`.

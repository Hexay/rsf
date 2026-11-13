# Oxide plugin host: handover (2026-11-13, fix-plugins13)

Branch `fix-plugins13` (from fix-plugins12 + master), worktree `/srv/agents/work/rf-plugins5`.
ABI stays **12** (no `HostAbi`/`HookAbi` layout change; `HookOut` gained Rust-side `position`,
`ints`, `id` read back from the same struct). Stand-in changed (`Standin/Impl/Calls.cs`,
`Routed.cs`, new `SendMessage.cs`) and RsfHost changed (`PlayerHooks.cs`, `Routing.cs`,
`EntityHooks.cs`): the shared `out/plugins/26139947` needs `task plugins:build` after the merge.
Branch-local host: `out/plugins13/host` (STANDIN=out/plugins13/standin); tests: `out/plugins13/t.sh`.
No truth to install.

## Done on fix-plugins13

- Plugin calls BasePlayer.Die, BaseMountable.DismountPlayer (only the mounted player; `lite` runs
  the full dismount), BaseOven.StartCooking/StopCooking (`plugins/calls.rs`); Component/GameObject
  SendMessage/BroadcastMessage/SendMessageUpwards (`Standin/Impl/SendMessage.cs`).
- Hooks (`plugins/spawn_hooks.rs`, placements from `out/modscan/ref/Rust.opj`): OnItemDeployed
  (DoDeploy_Slot), OnGrowableGather (PickFruit past CanPick), OnPlayerRespawn (BasePlayer.Respawn:
  SpawnPoint; SleepingBag.SpawnPlayer: a returned bag replaces it), OnStructureRepair.
- Hammer repair ported: `combat/repair.rs` (BUILDING.md § Hammer). Types with their own
  DoRepair/BuildCost (`OWN_REPAIR`: vehicles, siege, constructables, boats) are skipped.
  `truth::repair_fields` replaces `fields.repair_enabled/repair_item`; items carry
  `repair_as_component`.
- Repro script steps (`rsf-client bot/script.rs`): `voice <bytes>`, `swing <itemid> <prefab> [n]`,
  `only <bot> <step…>`. Scripts `data/repro/voice.txt` (`up --bots 2`), `data/repro/repair.txt`.
- Plugin test `tests/plugins/spawn.rs`: Die, SendMessage, OnPlayerRespawn's SpawnPoint.

## Voice relay vs vanilla (repro r1, 2 bots)

Layout (`VoiceData`: entity id u64 + BytesWithSize), the 8096 cap (8097 dropped), the speaker
included and the 100 m range all match. One difference, not fixed: vanilla's PlayerGrid moves a
player only in `NetworkPositionTick` (a tick that changed position/view angles) or at
ServerInit/StopSpectating, so after an admin teleport with no moving tick a player is still in its
old grid cell: vanilla did not relay to bot 1 (not even its own voice) at the rally and at 60 m,
ours did. Fix belongs in `events::heli::targets::players_in_grid` (shared with the patrol heli):
keep a per-player grid position updated where ours runs the tick's position change. The replay
diff does not compare relayed VoiceData (0 diffs reported while the sends differed): compare the
`out` VoiceData rows of `tap.jsonl` vs `replay/ours.jsonl` by hand.

## Not done / next

- Repair vs vanilla: `data/repro/repair.txt` did not exercise DoRepair yet: the box was not in
  view for the first swings ("woodbox_deployed not found": add a wait after `box`) and vanilla's
  MeleeHack rejected the hammer swings ("Entity too far away 0.53 m > 0.1 m"): `fight::swing_at`
  aims at pos.y+1 and its hit point is off a box's collider. Aim at the box centre with the hit
  point on its surface, then compare health/`note.inv` per swing. No vector probes for
  DoRepair/RepairCost yet. Mathf.RoundToInt is taken as half-to-even; float products as f32.
- OnItemDeployed, OnGrowableGather, the bag OnPlayerRespawn, OnStructureRepair, DismountPlayer and
  the oven calls are not exercised by the plugin test (the harness has no campfire prefab).
- Top-200 load check not rerun (last, fix-plugins11: 156 load / 149 ok):
  `task modscan:load PLUGINS=out/modscan/src/oxide-top200 PLUGINHOST=out/plugins13/host LOADOUT=…`.
- From before: OnPlayerViolation (rsf-antihack env callback), OnItemUse, OnFuelConsume,
  CanAcceptItem/OnItemAdded/Removed; Harmony routes ResourceDispenser.GiveResourceFromItem /
  AssignFinishBonus, Chat.sayImpl / Broadcast, BasePlayer.PlayerInit, SaveRestore.Load /
  DoAutomatedSave; bone children don't follow a moving parent; containers mirrored for
  StorageContainer only; `LootContainer.PopulateLoot`/`SpawnLoot` throw.

## Tools

- One plugin: `RSF_PLUGIN_LOAD_KEEP=1 target/debug/plugin-load --one <file.cs> --host <dir>`.
- botfarm repro in a worktree needs `target/sim/libsteam_api.so` (copy it from the cargo build
  dir's `steamworks-sys-*/out`; `stage_steam_lib` looks only under `target/sim/build`).

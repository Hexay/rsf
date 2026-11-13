# Oxide plugin host: handover (2026-11-13, fix-plugins9)

Branch `fix-plugins9` (from origin/master 58baf80b), worktree `/srv/agents/work/rf-plugins5`.
**Not gated**: pushed at the token budget. The plugin test passes (`tests::plugins`, own host
`out/plugins6/host`); run `tools/fixgate.sh` before merging. Outputs: `out/plugins6/`. How it
works: `docs/server/PLUGINS.md` (not yet updated for this branch: see below).

## State

- ABI 8 (HostApi `team`, HookAbi `value2`/`ints`): the shared `out/plugins/26139947` needs
  `task plugins:build` after merge (it was rebuilt for ABI 7 from 58baf80b).
- Last full load check (fix-plugins8): top 50 40/50 (ok 40), top 200 155/200 (ok 140). Not rerun
  on this branch.
- One plugin: `RSF_PLUGIN_LOAD_KEEP=1 target/debug/plugin-load --one <file.cs> --host <dir>`;
  the kept root's `logs/` has stack traces (delete it afterwards).

## Done this branch

- Hooks fired at vanilla points (`plugins/action_hooks.rs`, `plugins/team_hooks.rs`):
  OnExplosiveThrown/Dropped (`weapons/thrown.rs`), OnTurretTarget (autoturret + sentry
  `set_target`), CanMoveItem (`rpc_inventory::move_item`, player-owned items only; loot-panel moves
  do not fire it), OnCupboardAuthorize/Assign/Deauthorize/ClearList (`privilege/rpc.rs`), team
  hooks OnTeamCreate/Created/Leave/AcceptInvite/RejectInvite/Kick/MemberInvite/MemberPromote
  (`teams/console.rs`, `teams::set_leader`). Promote fires only while the new leader's entity
  exists; OnTeamDisband/Disbanded not fired.
- `RelationshipManager.FindTeam/FindPlayersTeam` read the server's teams (`Impl/Teams.cs`).
- `TerrainMeta.Path` with truth monuments.json as MonumentInfo proxies (`RsfHost/Monuments.cs`;
  the truth's world, not necessarily the server's map); Transform rotation/scale/TransformPoint;
  a component's name is its GameObject's.
- Tests: `tests/plugins/teams.rs` (OnTeamCreated + FindPlayersTeam, OnTeamLeave cancel,
  CanMoveItem cancel).

## Diagnosis of the 7 (+ MonumentFinder), this branch's host

- Now load clean: MonumentFinder (TerrainMeta.Path), Inbound, DiscordLogger.
- BuildingSkins: needs ImageLibrary (one-at-a-time dependency, not ours).
- Still NRE inside plugin code, cause not traced (no inner frame: a null from our surface):
  Build (OnServerInitialized), CustomVendingSetup (NextTick in OnServerInitialized),
  Authentication (OnPlayerChat), GrTeleport (CreateSpawnGrid timer). Next step: read each
  method in `out/modscan/src/oxide-top200/<P>.cs` for the null game singleton/field.

## Remaining

- Update docs/server/PLUGINS.md: the new hooks table rows, `team` read, monuments.
- Gate, merge, shared host rebuild (ABI 8).
- Dungeon cells/links, roads, rails on TerrainPath; World.SpawnedPrefabs is empty.
- Hooks inside a managed call are skipped (CanLootPlayer while CanBeLooted is routed).
- Older items: PersistantPlayerInfo store, inventory write-back beyond GiveItem, non-player
  health setters outside Hurt, `Physics.defaultPhysicsScene`, `WWWForm`, EnvSync,
  `TOD_Time.ProgressTime` writes; `vehicle/mount.rs` over 300 lines.

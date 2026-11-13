# Oxide plugin host: handover (2026-11-13, fix-plugins8)

Branch `fix-plugins8` (master 0a333217 merged), worktree `/srv/agents/work/rf-plugins5`.
Its own outputs are in `out/plugins6/` (`standin/`, `host/`, `load/` top-50, `load200/` top-200).
How it works: `docs/server/PLUGINS.md`. Oxide recon: `research/plugins-oxide-recon.md`.

## State

- Top 50: **40/50 load (ok 40)**, compile 10 (drift). Top 200: **155/200 load (ok 140, degraded
  15)**, compile 34, failed 11 (was 154, ok 131); failures are mostly one-at-a-time dependencies,
  Oxide.Ext.Discord, and missing API keys.
- Load check: `out/plugins6/load/load.md` (top 50), `out/plugins6/load200/load.md` (top 200, sources
  from `TOP=200 tools/modscan/fetch.sh`). Rerun: `target/debug/plugin-load --host out/plugins6/host
  --plugins <dir> --out <dir>`; one plugin: `--one <file.cs>`.
- ABI 7 (`RouteAbi.vec2`/`ret`, `HookAbi.value`, hook bool results). The shared
  `out/plugins/26139947` must be rebuilt (`task plugins:build`) once this branch merges.
- Top-50 compile failures are vanilla drift (checked against the 26139947 decomp); so are the
  top-200 ones seen (NetworkableId vs uint, FileStorage signatures, MiniCopter, NPCPlayerApex,
  ClientRPCPlayer, StringView).

## Done this branch

- Harmony routing site kinds (Call / Query / Gate) and a result slot; new sites
  EffectNetwork.Send, Item.SetItemOwnership, BasePlayer.CanBeLooted (Vanish's patches).
- Hooks fired at vanilla call sites: OnPlayerDeath, OnPlayerAttack, OnHammerHit, CanLootPlayer,
  CanMountEntity, OnEntityMounted, CanDismountEntity, OnEntityDismounted, OnOvenToggle,
  OnStructureUpgrade (PLUGINS.md § Entity hooks).
- Surface: `OXIDE_PUBLICIZED` (+ game version symbols) defined; Quaternion and Random externs in
  managed code; attribute ctors run vanilla; DontDestroyOnLoad, WaitForEndOfFrame/FixedUpdate;
  sky objects findable (`FindObjectOfType<TOD_Time>`); an empty `ItemSkinDirectory`.

## Remaining

- Top-200 hook ranking, still unfired: OnExplosiveThrown, OnTurretTarget, CanMoveItem,
  OnTeamAcceptInvite/Leave/Kick, OnCupboardAuthorize, OnPlayerVoice, OnPlayerLootEnd,
  OnItemCraftFinished, OnEntityEnter, CanCraft, OnItemDeployed, OnLootSpawn.
- A hook reached inside a managed call is skipped: CanLootPlayer does not fire while CanBeLooted is
  routed.
- Top-200 world surface: `TerrainMeta.Path` (monuments; MonumentFinder, a common dependency),
  `Physics.defaultPhysicsScene` (BuildingWorkbench), `WWWForm` (AdminLogger), EnvSync
  (ClearNight), `TOD_Time.ProgressTime` writes are not applied (AlwaysDay). NREs not yet traced:
  Build, Inbound, DiscordLogger (OnServerInitialized), Authentication (OnPlayerChat),
  BuildingSkins (OnPlayerConnected), CustomVendingSetup, GrTeleport (CreateSpawnGrid).
- Not routed: list/string results (GetConnectionsWithin, Chat.GetNameColor).
- PersistantPlayerInfo needs a server-side blueprint store; inventory write-back beyond GiveItem;
  non-player health setters outside Hurt fire no hook.
- `vehicle/mount.rs` is over 300 lines (was before this branch).

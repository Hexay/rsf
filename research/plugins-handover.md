# Oxide plugin host: handover (2026-11-13, fix-plugins6)

Branch `fix-plugins6` (from fix-plugins5, master merged), worktree `/srv/agents/work/rf-plugins5`.
Its own outputs are in `out/plugins6/` (`standin/`, `host/`, `load/`). How it works:
`docs/server/PLUGINS.md`. Oxide recon: `research/plugins-oxide-recon.md`.

## State

- Top 50 (`task modscan:load PLUGINHOST=out/plugins6/host LOADOUT=out/plugins6/load`):
  **40/50 load (ok 40, degraded 0)**; compile 10. Trajectory of ok: 26 → 35 → 37 → 39 → 40
  (HumanNPC: `GameManifest.GUIDToObject`).
- The 10 compile failures were each checked against the 26139947 decomp and install; all are
  vanilla drift. Examples: no public `BaseEntity.SetFlag`, `FileStorage` signatures,
  `NetworkableId` vs `uint`, `SamSite.serverTargets`, `TreeEntity.treeAdditions`,
  `NPCTalking.ConversationHost`, no `string.IsNullOrEmpty()` extension anywhere. Two had a cause
  on our surface, now fixed; what remains for each is drift:
  - XPerience: Oxide.MySql was missing; it is now built into the host.
  - SignArtist: a Unity protected virtual was made public; the stand-in now keeps it protected.
  The full error table is in `out/plugins6/load/load.md`.
- ABI 6. It adds `RouteAbi` and `original`/`routed` (Harmony routing), `group_subscribers`,
  `player`, `EntityInfo.group`, and the `metabolism`/`inventory` reads. The shared
  `out/plugins/26139947` must be rebuilt (`task plugins:build`) once this branch merges; before
  that, binaries on another ABI skip the plugin test.
- One-plugin diagnosis: `target/debug/plugin-load --one <file.cs> --host <dir>`.

## Done this branch

- Harmony routing (PLUGINS.md § Harmony routing): BasePlayer.Teleport and
  BaseEntity.SignalBroadcast. Vanish's real Teleport prefix runs at our port
  (`tests/plugins/harmony.rs`).
- Post-hooks: OnDispenserGathered, OnDispenserBonusReceived, OnCollectiblePickedup.
- `net.group` on proxies (NetGroups), so `RpcTarget.NetworkGroup` ClientRPCs reach the group. This
  also fixed the stand-in `BasePlayer.net` shadowing `BaseNetworkable.net`.
- PlayerSync: metabolism and inventory read into player proxies; metabolism writes go back
  (`WRITE_METABOLISM`). OnPlayerHealthChange fires from `combat::state::set_any_health`.
- Oxide.MySql (pin 611f50e) is a core extension in the host.

## Remaining

- PersistantPlayerInfo: needs a server-side per-player blueprint/persistence store
  (`PlayerBlueprints`, UserPersistance). The proxy keeps its default.
- More routing sites: add each to `rsf_plugins::sites!`, `plugins/route.rs`, `Routing.cs` and
  `Impl/Routed.cs`. Pick them from the top-50's Harmony targets (`out/modscan`). Non-void sites
  need a result slot in `RouteAbi`.
- Inventory write-back beyond GiveItem (an item's amount or removal on the proxy) is not
  applied.
- Non-player health setters outside Hurt fire no hook (decay ticks, sign wear, trap repair).

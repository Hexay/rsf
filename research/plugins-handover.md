# Oxide plugin host: handover (2026-11-13, fix-plugins5)

Branch `fix-plugins5` (from fix-plugins4), worktree `/srv/agents/work/rf-plugins5`. It keeps its
own outputs in `out/plugins5/` (`standin2/`, `host2/` = current; `host/` is a copy for the server
test; `load/`). How it works: `docs/server/PLUGINS.md`. Oxide recon: `research/plugins-oxide-recon.md`.

## State

- Top 50 (`task modscan:load PLUGINHOST=out/plugins5/host2 LOADOUT=out/plugins5/load`):
  **40/50 load (ok 39, degraded 1)**; compile 10, failed 0, crash 0. Trajectory of ok: 26
  (fix-plugins3) → 35 (fix-plugins4) → 37 (CUI + Harmony 2.4.2) → 39 (Assert.IsNotNull no-op).
  The 10 compile failures are vanilla API drift, as before.
- ABI 5: `HookAbi` (one struct for every entity hook: other/third entity, hit, item, flag,
  prefab, position), `HookItem`, `send_packet`, `send_snapshot`. fix-plugins4 is on master; the
  shared `out/plugins/26139947` was rebuilt from rf-plugins5 (`task plugins:build`, ABI 5), so
  master's ABI 4 binaries skip the plugin test until fix-plugins5 merges. Tests skip on an ABI mismatch.
- One-plugin diagnosis: `RSF_PLUGIN_LOAD_KEEP=1 target/debug/plugin-load --one <file.cs> --host <dir>`.
  To read the Oxide-patched game code (where a hook sits), decompile
  `out/modscan/ref/oxide-patched/Assembly-CSharp.dll` with ICSharpCode.Decompiler (a 10-line
  console app, not checked in).

## Done this branch

- CUI: the stand-in `Net.sv` is `RsfHost/NetServer.cs`, so vanilla's NetWrite/ClientRPC code
  writes the packets and the server sends the bytes as they are. The server spawns the
  CommunityEntity at boot when plugins are on (`plugins/net.rs`), with a `NetIds::aside` id, so
  turning plugins on does not shift other entities' ids. `SendEntitySnapshot` is real.
  InfoPanel, ZLevelsRemastered and Skins now load ok.
- Hooks: OnDispenserGather, OnDispenserBonus (item in/out), OnCollectiblePickup with the real
  `eat`, CanBuild, OnEntityBuilt.
- Harmony: Lib.Harmony 2.3.1.1 → 2.4.2. Vanish's patches now apply, and Vanish is ok.
- `Assert.IsNull/IsNotNull(…, message)` are `[Conditional]` no-ops, like IsTrue/IsFalse.
- Server test (`tests/plugins/`): CUI bytes on the wire, the community snapshot on join, gather
  ×3, a blocked and then an allowed pickup, the CanBuild/OnEntityBuilt arguments and cancel.

## Remaining

- HumanNPC: NRE in OnServerInitialized (its Harmony patch on `BasePlayer.get_IsBot` now applies;
  the NRE is the next problem, not yet looked at).
- Harmony routing (goal 3, not started). The plan for patching stand-in methods: managed reports
  patched methods (`Harmony.GetAllPatchedMethods`) through `hook_subscribed` into a second `Site`
  bitset. A ported function, e.g. `entity::antihack::teleport`
  (BasePlayer.Teleport, patched by Vanish), checks `patched(Site::X)`. When set, it calls the
  stand-in method through a new managed entry point, so prefix/postfix run. The original's effect
  comes back as the usual write-back and is applied with an unrouted variant (writes.rs must call
  that variant, or it recurses). Non-void targets need `__result` marshalled per site.
- Inventory/metabolism mirroring into proxies, PersistantPlayerInfo, and health setters outside
  Hurt firing hooks (goal 4): not started.
- OnDispenserGathered, OnDispenserBonusReceived and OnCollectiblePickedup (post-hooks) have no
  sites yet.
- `RpcTarget.NetworkGroup(funcName)` ClientRPCs from proxies NRE: proxies have no `net.group`.
- API drift (compile, 10): not ours to fix; see PLUGINS.md § Tests.

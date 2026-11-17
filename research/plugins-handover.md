# Oxide plugin host: handover (2026-11-17, fix-plugins26, plugins28 pass)

Branch `fix-plugins26` (from b23d5e26 = fix-plugins25), worktree `/srv/agents/work/rf-plugins5`.
ABI **16** (unchanged: hooks are name-mapped). Stand-in changed (`Standin/Impl/Physics.cs`
Rigidbody) and RsfHost changed (InteractHooks): the shared host needs `task plugins:build` from
the merged tree before the merge's plugin test. Truth: no new installs. Branch host
`out/plugins28/host` (stand-in `out/plugins28/standin`); `RSF_PLUGIN_TRUTH=out/plugins24/truth`.
Pushed ungated; checks run (`out/plugins28/test.sh`): plugins server test, gate clippy set
`--profile sim -D warnings` (incl. rsf-io), `cargo test -p rsf-plugins -p rsf-deploy`, porttags lint.

## Done in this pass

- Degraded/failed rows of the plugins27 final load, classified (`out/plugins28/one.sh <Name>`
  keeps Oxide's logs and first-chance traces):
  - ours, fixed: Underworld (Vanish.Disappear → `BasePlayer.OcclusionMakeSubscribersForget` NRE:
    the load check's player had no `net.group`; `plugin-load/world.rs` now spawns joined players
    in network group 1, subscribed to it); ZoneManagerAutoZones (`Rigidbody.detectCollisions`:
    Rigidbody's remaining data members and no-op force methods in `Standin/Impl/Physics.cs`).
  - plugin-side: CustomSpawnPoints (OnPluginLoaded(Spawns) runs before its own
    OnServerInitialized loads `configData`; Oxide load order, same on vanilla), BuildingSkins
    (`UnloadPlugin(Title)` with a spaced title fails, then OnPlayerConnected NREs; ImageLibrary is a
    compile row for another build), StatisticsDB (PlayerDatabase partner not in the corpus),
    StackSizeController Unload NRE (its vanilla-defaults download is refused by the HTTP policy),
    SurveyMySpot (Loaded checks ZoneManager before it loads), the six "Configuration file is
    corrupt" rows (first-run LoadDefaultConfig notice), missing partners outside the corpus
    (BetterChat, Coroutines, Clans, PoundBot, PlaceholderAPI, Economics, Oxide.Ext.Discord),
    RustIO* (file name ≠ class), Voter (API key), Welcomer/PluginUpdateNotifications (HTTP).
- 23 hooks at their vanilla points (PLUGINS-HOOKS.md rows after CanCombineDroppedItem):
  OnPlayerKicked (`conn::kick_player` = BasePlayer.Kick: admin kicks/bans, AntiHack, unresponsive,
  invalid rotation), IOnRconMessage → OnRconMessage/OnRconCommand (`rcon::run_command`),
  CanMannequinSwap/ChangePose (`MannequinEnv::plugin_refuses`, rsf-deploy default), OnMagazineReload,
  OnSprayCreate, OnBookmarkControl/Started/End/Ended, OnEntityDistanceCheck/VisibilityCheck/
  FromOwnerCheck (`rpc_surface::guards` only; ports that test a guard inline fire none),
  OnCounterTargetChange/ModeToggle, CanDeployItem, OnEntityMarkHostile, OnCrateDropped.
- Audit (`out/plugins28/audit.sh` → `out/plugins28/hook-audit.tsv`): subscribed and fired
  171 → 189 of 352; unfired subscriptions 303 → 274.

## Results

Top-500 load (ok / loaded of 498 / crash), plugin-load + host frozen at aa876f58:

| run | ok | loaded | degraded | failed | compile | crash |
|---|---|---|---|---|---|---|
| plugins27 final (3441a063) | 371 | 390 | 19 | 10 | 98 | 0 |
| plugins28 final (`out/plugins28/final`) | 373 | 390 | 17 | 10 | 98 | 0 |

- Only Underworld and ZoneManagerAutoZones changed (degraded → ok).
- 78-plugin soak (port 29730): aa876f58 had 14 errors. The 10 extra were StackModifier
  CanCombineDroppedItem NREs, because the dropped-item proxies had no `item`. That hook had never
  fired in an earlier soak because no drops merged. It is fixed in 468553ef (both items set from
  the server's). The rerun on 468553ef (`out/plugins28/final2`) had 4 errors, the same as the
  baseline (StackSizeController Unload NRE + 3 missing-partner warnings), 0 stand-in hits and
  server exit 0. No drops merged in that run, so the soak did not exercise the fix: only the
  plugins server test covers it.

## Next

- Unfired, most-used: OnNpcTarget (no AI), OnEntityEnter (trigger component as `this`),
  OnWeaponFired (no ProcessCLProject port), OnEntitySaved, OnMapMarkerAdded (no port),
  CanNetworkTo, item methods without a world (CanWearItem, OnItemSplit, OnLoseCondition,
  CanStackItem, OnMaxStackable), OnCorpsePopulate, OnSamSiteTarget (no port), OnEngineStarted
  (rsf-vehicle TryStartEngine needs the player), OnRecyclerToggle (no SVSwitch port), OnCardSwipe
  (no ServerCardSwiped port), OnPlayerTick (needs a PlayerTick proto in the host).
- The RPC guard hooks miss ports that check MaxDistance/IsVisible inline (`entity::guards`
  callers, ~23 sites).
- Older notes: `git show b23d5e26:research/plugins-handover.md`.

## Tools

- `out/plugins28/build.sh` (branch host + sim server/client + plugin-load), `out/plugins28/test.sh
  [quick]`, `out/plugins28/verify.sh <tag> <host> <bindir>` (top-500 load + 78-plugin soak, port
  29730), `out/plugins28/one.sh <Name> [host] [bindir]` (one row, Oxide root kept under
  `out/plugins28/one/<Name>/tmp`), `out/plugins28/opj.py <Hook>...` (opj entries),
  `out/plugins25/il.sh`.

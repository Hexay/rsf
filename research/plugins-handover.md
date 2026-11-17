# Oxide plugin host: handover (2026-11-17, fix-plugins22, plugins24 pass)

Branch `fix-plugins22` (from fix-plugins21 431f7d82 + 616aa985), worktree `/srv/agents/work/rf-plugins5`.
ABI **16** (unchanged). The shared host needs `task plugins:build` at the merge (stand-in `Routed.cs`
and RsfHost changed). Truth to install (unchanged from plugins23): `out/truth-stage/plugins23/skinnables.json`
→ `out/truth/26139947/`. Branch host `out/plugins24/host`; `out/plugins24/truth` = shared truth +
skinnables (`RSF_PLUGIN_TRUTH`). Pushed ungated; checks run: plugins server test (19 plugins),
clippy -D warnings (rsf-server, rsf-plugins), rsf-plugins tests, porttags lint.

## Done in this pass

- Hook audit (PLUGINS-HOOKS.md § Coverage audit; `out/plugins24/hook-audit.py`, gitignored, →
  `hook-audit.tsv`): subscribed-and-fired 76 → 101 of 352; unfired subscriptions 596 → 473.
  New: `plugins/world_hooks.rs` + `RsfHost/WorldHooks.cs` (25 hooks; table rows in PLUGINS-HOOKS.md),
  ban/unban via `users::set_hooked`/`remove_hooked`. Test `tests/plugins/actions.rs`.
- Harmony (PLUGINS-HARMONY.md): routes Chat.say, both Chat.BroadcastPlayerAction, BaseMountable.MountPlayer,
  BaseOven.SVSwitch (`route_entity.rs`, `RoutingMore.cs`); test `tests/plugins/harmony_more.rs`.
- Load check (PLUGINS-SOAK.md): `--one` stages `[PluginReference]` partners (`plugin-load/deps.rs`),
  partner compile errors count against the partner (`rank.rs`), Fresh world serves spawn populations
  (`rsf_plugins::spawns`). Of the 16 harness-only rows: 14 ok in one-plugin runs (`out/plugins24/sub/`),
  SurveyMySpot = plugin-side load order, MagicEconomicsPanel = Economics not in the corpus.

## Results

- Top-500 load: the plugins24 run is invalid (plugin-load was rebuilt mid-run → 424 "crash"
  No such file). Rerun: `RSF_PLUGIN_TRUTH=out/plugins24/truth RSF_PLUGIN_DEPS=out/modscan/src/oxide-top500
  target/debug/plugin-load --host out/plugins24/host --plugins out/modscan/src/oxide-top500 --out
  out/plugins24/load500` (~25 min; build nothing in the worktree meanwhile). Baseline plugins23: 389/498
  load, 360 ok; expect +14 ok from the harness rows.
- 78-plugin soak: `out/plugins24/soak78` (see soak78.log; baseline plugins23 4 errors / 0 stand-in hits).

## Next

- Unfired, most-used: OnNpcTarget + targeting family (no AI), OnEntityEnter (triggers), OnWeaponFired
  (no ProcessCLProject port), OnQuarryGather, OnItemResearch, OnMapMarkerAdded, OnVendingTransaction.
- OnServerUserRemove: users loaded from cfg at boot are not mirrored into `ServerUsers.users`.
- OnTick fires per sim step, not at `server.tickrate`.
- Harmony next: TreeEntity.DidHitMarker, TimedExplosive.SetFuse, CalculateGatherBonus,
  ItemContainer.CanAcceptItem, DisbandTeam/leaveteam, RespawnAt/StartHealth; ElectricSwitch.RPC_Switch
  needs a fixture. Older notes: `git show 431f7d82:research/plugins-handover.md`.

## Tools

- `out/plugins24/test.sh` (RsfHost rebuild + plugins server test), `final.sh`, `sweep.sh` (load + soak).
- Soak, one plugin, top 500, truth dump, branch host: as `git show 431f7d82:research/plugins-handover.md` § Tools.

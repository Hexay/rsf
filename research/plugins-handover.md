# Oxide plugin host: handover (2026-11-17, fix-plugins25, plugins27 pass)

Branch `fix-plugins25` (from f5b845de = fix-plugins24), worktree `/srv/agents/work/rf-plugins5`.
ABI **16** (unchanged: hooks are name-mapped). Merged origin/master (a25a56a2) and
origin/fix-events24-pin (heli safe-zone check, NPC-creator dud check, TryToSpread moved to
`fireball_spread.rs`; hooks kept at vanilla's points). The shared host needs `task plugins:build`
at the merge (RsfHost InteractHooks/EntityHooks/GatherBuild changed; stand-in unchanged). Truth: no
new installs. Branch host `out/plugins27/host`; `RSF_PLUGIN_TRUTH=out/plugins24/truth`.
Pushed ungated; checks run (`out/plugins27/test.sh`): plugins server test, gate clippy set
`--profile sim -D warnings`, `cargo test -p rsf-plugins -p rsf-deploy`, porttags lint.

## Done in this pass

- 28 new hooks (+ CanBeTargeted at heli guns) at their vanilla points (PLUGINS-HOOKS.md table, rows after OnCargoShipEgress):
  OnVendingTransaction + OnTrapTrigger via defaulted rsf-deploy env methods
  (`VendingEnv::on_transaction`, `TrapEnv::on_trigger`; vector harness unchanged), OnQuarryGather
  (server `to_hopper`), heli door guns (CanBeTargeted at InFiringArc, OnHelicopterTarget at a new
  SetTarget port; host adds `leftGun`/`rightGun`), CanHelicopterStrafe/UseNapalm, OnTurretStartup/
  Shutdown (after the rsf-io step, from its queued sound effect: not cancellable), OnExplosiveDud,
  OnMlrsFire/Fired/FiringEnded, OnWeaponReload, OnPayForPlacement, OnTerrainInitialized (boot),
  CanLock/CanUnlock (code + key locks), OnCodeChanged, OnDoorKnocked, OnStashHidden,
  OnButtonPress, OnMixingTableToggle, OnHotAirBalloonToggle, OnCrateHackEnd, CanRenameBed,
  OnVendingShopRename, OnToggleVendingBroadcast, OnPlayerSleepEnd.
- plugins26's notes checked against IL: OnFireBallSpread is at vanilla's point (after Spawn, like
  vanilla); OnFlameThrowerBurn fires after Spawn (vanilla before; effects queue either way);
  CanBeTargeted now fires for heli guns.
- Audit (`out/plugins27/hook-audit.tsv`, fired list `out/plugins27/fired.txt`): subscribed and
  fired 143 → 171 of 352; unfired subscriptions 355 → 303. The opj is a later build's: read its
  injection indices against 26139947's IL (`out/plugins25/il.sh`).

## Results

Top-500 load (rows = ok / loaded of 498 / crash):

| run | binaries | ok | loaded | crash |
|---|---|---|---|---|
| plugins23 | — | 360 | 389 | — |
| before | a9dcc51c (`out/plugins25/before`) | 364 | 382 | 9 |
| after | f0cd4af5 (`out/plugins25/after`) | 365 | 384 | 6 |
| final | 3441a063 (`out/plugins27/final`) | 371 | 390 | 0 |

- Every "crash" row was a 120 s timeout while a build ran; each one is ok in the next run.
  final vs after: only the 6 crash rows changed (AdminNoLoot..AdvancedGather → ok).
- plugins24's +14 harness-only rows show up from plugins23 to before (BombTrucks, EntityReducer, 12
  Magic*Panel → ok). It is offset by the crash timeouts and by rows that now reach their staged
  partners: CustomSpawnPoints and Underworld degraded (partner NREs), ZoneManagerAutoZones
  degraded (Rigidbody.detectCollisions), Rustcord compile (Oxide.Ext.Discord).
- 78-plugin soak (port 29730, with LD_LIBRARY_PATH): 4 errors in each of baseline
  (`out/plugins27/before-soak`), after (`out/plugins27/after-soak`) and final
  (`out/plugins27/final/soak78`). Same rows each time (StackSizeController Unload NRE + 3
  missing-partner warnings), 0 stand-in hits, server exit 0.

## Next

- Unfired, most-used: OnNpcTarget (no AI), OnEntityEnter (trigger component as `this`),
  OnWeaponFired (no ProcessCLProject port), OnEntitySaved, OnMapMarkerAdded (no port),
  CanNetworkTo, item methods without a world (CanWearItem, OnItemSplit, OnLoseCondition,
  CanStackItem, OnMaxStackable), OnCorpsePopulate (corpse filled before spawn), OnSamSiteTarget
  (no port), mannequin RPCs, OnEntityReskin (no reskin port), OnEventTrigger (component `this`),
  OnPlayerTick (needs a PlayerTick proto in the host), OnTechTreeNodeUnlock (node instance).
- OnPayForPlacement fires after OnEntityBuilt (ours pays last; vanilla pays inside DoPlacement).
- Older notes: `git show f5b845de:research/plugins-handover.md`.

## Tools

- `out/plugins27/test.sh [quick]` (host rebuild, plugins test, then gate clippy, unit tests,
  porttags), `out/plugins27/verify.sh <tag> <host> <bindir>` (baseline soak rerun once, then
  top-500 load + 78-plugin soak, port 29730, LD_LIBRARY_PATH set), `out/plugins25/il.sh`,
  `out/plugins24/hook-audit.py`.

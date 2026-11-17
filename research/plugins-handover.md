# Oxide plugin host: handover (2026-11-17, fix-plugins25, plugins27 pass)

Branch `fix-plugins25` (from f5b845de = fix-plugins24), worktree `/srv/agents/work/rf-plugins5`.
ABI **16** (unchanged: hooks are name-mapped). Not merged with origin/master (58b00879 was not on
it at push time): merge origin/master once it is. The shared host needs `task plugins:build` at
the merge (RsfHost InteractHooks/EntityHooks/GatherBuild changed; stand-in unchanged). Truth to
install (unchanged since plugins23): `out/truth-stage/plugins23/skinnables.json` →
`out/truth/26139947/`. Branch host `out/plugins27/host`; `RSF_PLUGIN_TRUTH=out/plugins24/truth`.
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

PENDING: see § Verify runs below (filled in when the runs finish).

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

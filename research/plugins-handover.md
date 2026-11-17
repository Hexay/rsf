# Oxide plugin host: handover (2026-11-17, fix-plugins23, plugins25 pass)

Branch `fix-plugins23` (from 58b00879 = a9dcc51c + the host.rs test fix), worktree
`/srv/agents/work/rf-plugins5`. ABI **16** (unchanged: hooks are name-mapped). The shared host needs
`task plugins:build` at the merge (RsfHost changed: `InteractHooks.cs`, EntityHooks, PlayerHooks;
stand-in unchanged). Truth to install (unchanged since plugins23):
`out/truth-stage/plugins23/skinnables.json` → `out/truth/26139947/`. Branch host `out/plugins25/host`;
`RSF_PLUGIN_TRUTH=out/plugins24/truth`. Pushed ungated; checks run: plugins server test (20 plugins),
clippy -D warnings (rsf-server, rsf-plugins, all targets), `cargo test -p rsf-plugins`, porttags lint.

## Done in this pass

- 27 hooks at their vanilla points (PLUGINS-HOOKS.md table, rows from OnDoorClosed down):
  `plugins/interact_hooks.rs` (doors, signs, vending, stash, spinner, push, bags, code change,
  revive/healing, research, CanChangeGrade/CanAffordUpgrade, CanDropActiveItem,
  OnPlayerDropActiveItem), `plugins/event_hooks.rs` (OnMeleeAttack, OnFireBallDamage, airdrop trio,
  OnCargoShipEgress), OnPlayerRecovered, OnItemCraftCancelled; host `RsfHost/InteractHooks.cs`;
  test `tests/plugins/interact.rs`.
- Audit (`out/plugins25/hook-audit.tsv`): subscribed-and-fired 101 → 128 of 352; unfired
  subscriptions 473 → 399.

## Results: pending (runs not read by plugins25)

`out/plugins25/verify.sh <tag> <host> <bindir>` = top-500 load then 78-plugin soak on frozen
binaries; summary in `out/plugins25/<tag>/verify.log`.
- Baseline (a9dcc51c, started this pass): `out/plugins25/before/` (host-base, bin). Baseline
  plugins23: 389/498 load, 360 ok; soak 4 errors, 0 stand-in hits. Expect +14 ok (plugins24 rows).
- After (f0cd4af5): once `out/plugins25/bin-after` + `host-after` exist (frozen by a background
  build) and `before` has finished: `bash out/plugins25/verify.sh after out/plugins25/host-after
  out/plugins25/bin-after` (background, ~1 h; never rebuild those dirs while it runs). Compare
  load status counts and soak.md error groups with `before`.

## Next

- Unfired, most-used: OnNpcTarget + targeting family (no AI), OnEntityEnter (triggers), OnWeaponFired
  (no ProcessCLProject port), OnQuarryGather / OnVendingTransaction (in rsf-deploy: need an env
  callback), OnMapMarkerAdded (no port), CanWearItem, OnItemSplit, OnLoseCondition; turret
  startup/shutdown/toggle (rsf-io, engine-free).
- OnAirdrop fires before the plane spawns: skipped when the entity has no view yet.
- Older notes: `git show a9dcc51c:research/plugins-handover.md`.

## Tools

- `out/plugins25/test.sh` (host rebuild, plugins test, clippy, rsf-plugins tests, porttags),
  `il.sh Type::Method [from] [to]` (IL numbered by opj InjectionIndex), `verify.sh`.

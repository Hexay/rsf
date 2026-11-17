# Oxide plugin host: handover (2026-11-17, fix-plugins24, plugins26 pass)

Branch `fix-plugins24` (from ee51d0cc = fix-plugins23), worktree `/srv/agents/work/rf-plugins5`.
ABI **16** (unchanged: hooks are name-mapped). Not yet merged with origin/master (58b00879 was
not on it at push time): merge origin/master once it is. The shared host needs
`task plugins:build` at the merge (RsfHost/InteractHooks.cs changed; stand-in unchanged). Truth
to install (unchanged since plugins23): `out/truth-stage/plugins23/skinnables.json` →
`out/truth/26139947/`. Branch host `out/plugins26/host`; `RSF_PLUGIN_TRUTH=out/plugins24/truth`.
Pushed ungated; checks run: plugins server test, clippy -D warnings (rsf-server, rsf-plugins,
all targets), `cargo test -p rsf-plugins`, porttags lint (`out/plugins26/test.sh`).

## Done in this pass

- 15 hooks at their vanilla points (PLUGINS-HOOKS.md table, rows after OnCargoShipEgress):
  targeting bool answers CanHelicopterTarget / CanHelicopterStrafeTarget (heli `myAI`, added on
  first use), CanBradleyApcTarget, CanBeTargeted (player turrets + NPC sentries); CanUseVending,
  CanCombineDroppedItem, OnMeleeThrown, OnLootNetworkUpdate; `plugins/server_hooks.rs`
  OnServerMessage (Chat.Broadcast original) + OnClientCommand; cargo harbor
  approach/arrived/leave; OnFireBallSpread, OnFlameThrowerBurn. Test rows in
  `tests/plugins/interact.rs`.
- Audit (`out/plugins26/hook-audit.tsv`, fired list `out/plugins26/fired.txt`): subscribed and
  fired 128 → 143 of 352; unfired subscriptions 399 → 355.

## Results: pending (still running when plugins26 stopped)

`out/plugins25/verify.sh <tag> <host> <bindir>` = top-500 load then the 78-plugin soak on frozen
binaries. A background chain runs `before` (a9dcc51c, host-base + bin) and then `after`
(f0cd4af5 = plugins25's hooks, `out/plugins25/host-after` + `bin-after`); never rebuild those
dirs while it runs.
- Read: `out/plugins25/{before,after}/verify.log` (load500 EXIT + status counts from
  `load500/load.json`, then soak EXIT + the soak78.log tail). Compare the `"status"` counts and
  the error groups in `soak78/soak.md` between the two.
- Baseline (plugins23): 389/498 loaded, 360 ok; soak 4 errors, 0 stand-in hits. Expect about +14
  ok from the plugins24 rows. A drop in `after` = a plugins25 regression to fix.
- fix-plugins24 (this pass) has no verify run yet: freeze its binaries + `out/plugins26/host`
  into new dirs and run `verify.sh` with a new tag once the chain is done (shared soak port
  29720: one run at a time).

## Next

- Unfired, most-used: OnNpcTarget (no AI), OnEntityEnter (triggers), OnWeaponFired (no
  ProcessCLProject port), OnQuarryGather / OnVendingTransaction (rsf-deploy: need an env
  callback), OnMapMarkerAdded (no port), CanNetworkTo (nine `&World` callers), CanWearItem /
  OnItemSplit / OnLoseCondition / CanStackItem / OnMaxStackable (item methods with no world),
  OnCorpsePopulate (our NPC corpse fills its loot before the corpse spawns; reordering moves uids),
  turret startup (rsf-io) and mannequin RPCs (rsf-deploy) need env callbacks; OnEntityReskin
  needs the reskin ported.
- OnAirdrop fires before the plane spawns: skipped when the entity has no view yet.
- Older notes: `git show ee51d0cc:research/plugins-handover.md`.

## Tools

- `out/plugins26/test.sh` (host rebuild, plugins test, clippy, rsf-plugins tests, porttags),
  `out/plugins25/il.sh Type::Method [from] [to]` (IL; `ret` lines are dropped, so indices after a
  `ret` run low compared with opj InjectionIndex), `out/plugins25/verify.sh`,
  `out/plugins24/hook-audit.py`.

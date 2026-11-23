# Exact pass: wiring and proving a breadth system

A breadth pass leaves ports `covered` (a `/// port:` tag, often unwired). The exact pass turns them
`verified` (`porttags progress`: a `data/vectors/**/<T.M>.jsonl`, or a hit in the merge wave's
coverage) without regressing. First run: electricity, fix-exact-io (2026-11-21),
207 → 272 verified; its handover is research/io-handover.md. Round 3 (2026-11-21) ran it on ai (18 → 90),
vehicles, events/spawn and the small systems; each system's open blockers are in its handover's § Exact pass.
Round 6 (2026-11-22): livestock shadow host, truth gaps, npc spawns (research/ai-handover.md), core
vectors, snapshot order, bench gaps (research/core/).

## Order

1. **Baseline.** `task port:progress -- --systems`, and list covered-but-unverified tags per file
   (a 30-line script over `porttags` output: tag, file, traced/called). Split them into
   "wired but untraced", "unwired", "host-only". The first group is the cheap win.
2. **Recapture the system's vectors** on your own det vanilla clone before touching code
   (tools/vectors-run.sh per dir, `tools/locked.sh vanilla`, own PORT and TAP_BIN). Check each dir with
   `RSF_IO_VECTORS=<dir> cargo test -p rsf-io --test vectors -- --nocapture`. Sort every fail into:
   harness gap (fix the harness: `Port::ignored`, field encoders, `check.rs`), probe gap (fix the
   probe toml, recapture), or port bug (fix the port). Copy the fresh files over `data/vectors/<dir>`;
   keep old files the new scenarios didn't reach if they still pass.
3. **Coverage marks.** A wired rsf-io port with no `traced(...)` records nothing. Add
   `crate::trace::mark("T.M")` as its first line (rsf-io build.rs collects the literal). Mark per
   class branch, never once above a `match` on the kind (see Pitfalls).
4. **Pure refactors first** (persistence: Save/Load per override). Keep the code paths, move them into
   one fn per vanilla override, each `#[crate::probe::hit]` with one tag. Prove with
   `tools/ab-bytes.sh <master replay> <branch replay> <3–4 entries>`: every file identical except
   `coverage.json`. Diff the coverage hit sets both ways; explain every dropped tag.
5. **Behaviour-changing wiring** (life: ServerInit/PostServerLoad/DoServerDestroy) as its own push,
   judged by regress plus vectors. Quote the vanilla line for each intended change in the commit.
6. **TODO(exact)**: resolve against `out/decomp/<build>`; a probe only when the decompile can't say.
7. **Per push**: merge origin/master, `tools/prepush.sh`, `tools/fixgate.sh`, push the gated sha
   (`git push origin <sha>:refs/heads/<branch>`), message the coordinator.

## Proof rules

- A new server port tag vanilla calls needs `data/vectors/server/**` vectors or a
  `Vector-Skip: <T.M>: <why>` trailer. In the exact pass a trailer is allowed only when regress
  coverage shows the tag hit by passing entries; name them (count + io-* examples).
- A tag no entry hits and no vector covers is not proven: capture vectors, or leave it where master
  had it (a secondary tag line on the shared fn) and list it as a blocker. Don't trailer it.
- Fixgate stops at `porttags lint` before regress, so it can't hand you the coverage the trailers
  need. Run `task regress -- -j 4` from a clean detached gate worktree on the commit, read
  `out/regress/*/last-<worktree>-<pid>/coverage.json`, write the trailer commit, then gate again.
- A changed linked crate (rsf-io, rsf-vectors, rsf-io build.rs) selects ALL entries.

## Tools

- `tools/ab-bytes.sh` (one hold); master binary `out/bin/<sha>/replay`; copy your branch binary out of
  `target/` before the next build replaces it.
- A detached gate worktree (`git worktree add --detach ../<wt>-gate <sha>`, `ln -s` the shared out)
  runs prepush/fixgate/regress on a fixed commit while you keep editing the main worktree.
- `porttags lint` output in full: `out/prepush-<worktree>/lint.txt` (prepush prints only the tail).
- Vanilla overrides and subclasses: `grep -l 'class X : Base\b' out/decomp/<build>/src/Assembly-CSharp/*.cs`;
  dispatch on `Kind` (rsf-io's class map) rather than the type string so subclasses follow.
- Coverage in an engine-free crate: `rsf_vectors::cover::hit("T.M")` (on under `RSF_COVERAGE`, merged into
  coverage.json). Never wire it to a helper like rsf-vehicle `env::traced`: those names include engine
  answers, not ports.
- `porttags shared` lists fns whose hits are suspect (≥2 tags, or a kind match after the hit);
  `porttags dupes` lists vanilla methods tagged at more than one site.
- Which tagged fns actually run: an LLVM coverage build (`-C instrument-coverage` on the system crates AND
  rsf_server AND replay: the profiler runtime and generic instantiations live there), build dir under
  /srv/agents/cache/cargo, entries at `-j 1`. Recipe and script: research/ai-handover.md § Exact pass.
- Before trusting an A/B diff, run master against itself on that entry (a control).

## What was slow

- Full vector recapture: ~23 dirs × 40–200 s on one clone; start it first, in the background.
- Fixgate ALL: ~30 min (build 6 min, clippy ×2, regress 186 entries). A lint fail costs the build
  before it; run `tools/prepush.sh` (lint included) before fixgate.
- The lint → coverage → trailer loop costs one extra regress run; plan for it.

## Pitfalls

- `#[hit]` fires on fn entry, before any class check. A shared dispatcher tagged with a class's
  method (audio load/save, the old spawn::load) records that tag for every caller: false verified.
  Same for a `trace::mark` above a kind match (RFBroadcaster vs RFReceiver.DoServerDestroy).
- Only a fn's first `/// port:` tag is recorded; extra tags stay unverified until split out.
- Splitting a secondary tag into its own fn makes lint call it a "new port fn".
- A live snapshot (every regress entry) skips PostServerLoad: those ports need vectors from a disk-load
  scenario, regress never proves them.
- Invoke names collide across classes (SmartSwitch and IndustrialConveyor both "Unbusy"): dispatch
  on the node type.
- A probe's `like` overwrites its State/Graph/Statics/Roots: put shared statics on the source probe.
- The det tap sets frame budgets to 1e9; record them as statics or budget-derived rets fail.
- Don't `git stash -u` in an rf-* worktree (eats the out symlink); plain stash is fine.
- A Save vector checks the bench's whole disk save of `this` after the call against vanilla's (its
  `msg` decodes from pre's save, output discarded); a Load's `disk` still skips (it is vanilla's post state).
- A vector run with skips proves nothing for the skipped tags (ovens-load: a field ours can't set skipped
  all 6). Claim a tag only with pass > 0 and 0 skipped.
- Unpinned draws use one stream per site, seeded from the site string (rand/streams.rs). Moving a draw
  must keep its site string; only `at` (file:line) may change.
- Moving a tag onto another fn makes lint treat it as a new port fn: it needs an entry hit or vectors,
  else leave it where master had it.
- Every regress entry is byte-deterministic since fix-detai (ai5-roam/ai9-bears/ai10-critters were not:
  HashMap order in animal::shadow). Check with `tools/det-twice.sh` (docs/net/replay/REGRESS.md § Determinism).
- `porttags progress` verified reads the rev's merge-wave coverage (stable); off master, or before a
  wave ran on it, it warns and falls back to every out/regress/*/coverage.json, which jitters. Quote
  your own gate's: `--coverage last-<worktree>-<pid>`.
- prepush only compile-checks tests. Before pushing, run
  `cargo test --profile sim --no-default-features -p rsf-server -p replay -p capdiff`.
- Adding or deleting an ECS component can reorder bevy queries: byte A/B it wide, not on 3 entries.
- A capped `timeout N bash -c 'until…'; next` exits 0 through `next`: read the job's own rc line before
  touching the tree.
- A `Vector-Skip` trailer asserts exactness: never on a body with `TODO(exact)` holes.
- Puppet replay: a pinned delivery is vanilla's per-viewer `SendAsSnapshot` at its stamp; never snap it
  to a grid (residuals span ±62 ms; research/core/snapshot-order.md).

## Open, across systems

- Behaviour pushes that replace inline server code with the ports: turrets (autoturret/), doors,
  racks, vehicle mountable/health `*_port.rs`, the 148 rsf-vehicle XEnv ports, swimming-NPC leaves (no host yet).
- Disk-load and spawn scenarios for code no entry reaches: Door.PostServerLoad, CH47, Bradley (no
  vector harness yet); boats/trains partly (vehicles-handover.md § Exact pass). Pattern:
  data/scenarios/ovens-load.txt (load), io-persist.txt (a Save: `vector::save_this` when the fn takes a class part).
- Livestock FSM host: a shadow host (writes nothing) is in progress; next it drives the -r3 animals and
  walks the herd. research/ai-handover.md § fix-livestock.
- Tap: no frame (`f`) on server sends, so puppet deliveries go at stamp time. Add the field, recapture,
  pin each delivery to its frame (research/core/snapshot-order.md).
- Stream-inferred window closes (`stream_pins.window_closes`) land late; recapture those windows with the
  invoke probes rather than special-casing (research/core/bench-gaps-r6.md § Open).
- -r3 hurt-draw shortfall: bites without a `SenseComponent.Hurt` draw; needs a probed window where it
  recurs (research/ai-handover.md § fix-npc-spawn).
- Unpinnable in-window predators (no tap `spawn` prefab): ai11-critters, ai8-roam, events27-halloween,
  gather-cooldown, vehicles-samdip2. Recapture, as the -r4 windows were (§ fix-npc-spawn).
- herd2-puppetpose: ours' leave-table dismount puts rsfbot1 inside the terrain; antihack kicks it at
  10.33 s, so later deliveries have no viewer (research/core/snapshot-order.md § Final model).
- Join-frame wobble: under load (~7) the default path joins the player at fewer frames, same draws
  (research/ai-handover.md § fix-livestock, "Wobble evidence").
- Core leftovers (skip-only vectors, load gaps, TriggerParent sleep gate): research/core/core-vectors-r6.md
  and bench-gaps-r6.md, § Open.
- Tooling: pin `progress` to one run's coverage; dedupe via `porttags dupes`. Every tag resolves
  (Unity/Clans/mscorlib in the ledger since fix-ledger); lint fails on any that doesn't.
- rsf-unity gaps (ai TODO(exact) ~32): RoundToInt/CeilToInt, SmoothDamp, SmoothStep, PerlinNoise,
  MoveTowards, Plane, Matrix4x4, Bounds; settle any disagreement offline against
  crates/rsf-unity/src/unity_math_cal.json first.

## Electricity blockers (open)

- Closed (fix-capture): the ElectricBattery / ElectricWaterWheel / ElectricWindmill / Sprinkler /
  IndustrialStorageAdaptor Saves (own fns, `data/vectors/server/io-persist{,-load}`) and PressButton /
  TimerSwitch PostServerLoad (`data/vectors/io-persist-load`): scenarios `io-persist.txt` + `io-persist-load.txt`.
- ModularCarGarage: no server garage (lift, occupant trigger, module editing); GarageEnv unimplemented.
- ElectricGenerator ServerInit/PostServerLoad: ForcePuzzleReset is scheduled by the determinism
  start TABLE; wiring the port would schedule it twice.
- StringLights / ChristmasLights / DeployableBoomBox Save/Load: no server state for them.
- Industrial prevent-building colliders: Host no-op.

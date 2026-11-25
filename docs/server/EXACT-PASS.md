# Exact pass: wiring and proving a breadth system

A breadth pass leaves ports `covered` (a `/// port:` tag, often unwired). The exact pass turns them
`verified` (`porttags progress`: a `data/vectors/**/<T.M>.jsonl`, or a hit in the merge wave's
coverage) without regressing. First run: electricity, fix-exact-io (2026-11-21),
207 → 272 verified; its handover is research/io-handover.md. Round 3 (2026-11-21) ran it on ai (18 → 90),
vehicles, events/spawn and the small systems; each system's open blockers are in its handover's § Exact pass.
Round 6 (2026-11-22): livestock shadow host, truth gaps, npc spawns (research/ai-handover.md), core
vectors, snapshot order, bench gaps (research/core/). Round 7 (2026-11-23): tap send frames, determinism,
mount pins and update frames, vehicle wiring, livestock live opt-in, core bench (handovers in § Open).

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
   `tools/ab-bytes.sh <parent replay> <branch replay> <3–4 entries>`: every file identical except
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
- Claim a vector tag only when every vector of it passes, 0 skip, no known line, and the body has no
  `TODO(exact)` (research/core-bench-handover.md § Method).
- A pass that rides on a callee with a `TODO(exact)` hole or an unported callee is luck, not a claim
  (GetMaxSpeed/IsSwimming on an unkept `swimmingState`). A `Vector-Skip` asserts exactness: never on
  such a body, and only with evidence.
- Disk-only Save vectors (`Save(forDisk)`) prove the disk branch only; the network branch needs its own
  capture or entry hits.
- coverage.json `hits` is a list of names without counts: grep `"T.M"`, never `"T.M":<n>` (that missed
  Heal's 21 entries and called it "vectors only"; research/core-bench-handover.md push 4).
- Fixgate stops at `porttags lint` before regress, so it can't hand you the coverage the trailers
  need. Run `task regress -- -j 4` from a clean detached gate worktree on the commit, read
  `out/regress/*/last-<worktree>-<pid>/coverage.json`, write the trailer commit, then gate again.
- A changed linked crate (rsf-io, rsf-vectors, rsf-io build.rs) selects ALL entries, unless only its comments changed.

## Tools

- `tools/ab-bytes.sh` (one hold, passes `--fresh` and `--keep 200`); master binary `out/bin/<sha>/replay`;
  copy your branch binary out of `target/` before the next build replaces it.
- A detached gate worktree (`git worktree add --detach ../<wt>-gate <sha>`, `ln -s` the shared out)
  runs prepush/fixgate/regress/bench on a fixed commit while you keep editing the main worktree.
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
  Cheaper: `cover::hit` on every unverified tag in a probe worktree, one regress run (vehicles found none
  reached: research/vehicles/exact-pass.md § Wire pass; don't repeat without new wiring).
- Core bench: `RSF_VECTORS_ALL=1 … cargo test --profile sim -p rsf-server --test vectors`; candidates in an
  untracked `data/vectors/server/zz-cand`, never committed (research/core-bench-handover.md § Method).
- Snapshot sends per entity and connection: `snapcount.py <vanilla tap> <ours run dir> --ent <uid>`
  (b1a660456, not on master); probe totals per site: report.txt `site` lines (research/net-handover.md).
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
- Lint treats a split-out secondary tag, a tag moved onto another fn and a renamed tag (bare property
  name → `get_X`/`set_X`) as a new port fn: it needs an entry hit or vectors. Do it only in the commit
  that claims it, else leave it where master had it (research/core-bench-handover.md § Rule).
- A live snapshot (every regress entry) skips PostServerLoad: those ports need vectors from a disk-load
  scenario, regress never proves them.
- Invoke names collide across classes (SmartSwitch and IndustrialConveyor both "Unbusy"): dispatch
  on the node type.
- A probe's `like` overwrites its State/Graph/Statics/Roots: put shared statics on the source probe.
- A `save = true` probe on a fn that runs before ServerInit (NPCNetworking.InitShared on a LivestockAnimal)
  threw out of the tap and stalled vanilla's FSM queue. Since d15d8b8b9 the node records `save_error`
  instead (docs/net/PROBES.md § Vectors, `save`); a capture from before 2026-11-23 with such a probe is suspect.
- The det tap sets frame budgets to 1e9; record them as statics or budget-derived rets fail.
- A Save vector checks the bench's whole disk save of `this` after the call against vanilla's (its
  `msg` decodes from pre's save, output discarded); a Load's `disk` still skips (it is vanilla's post state).
- A vector run with skips proves nothing for the skipped tags (ovens-load: a field ours can't set skipped
  all 6). Claim a tag only with pass > 0 and 0 skipped.
- Unpinned draws use one stream per site, seeded from the site string (rand/streams.rs). Moving a draw
  must keep its site string; only `at` (file:line) may change.
- Every regress entry is byte-deterministic since fix-detai; check with `tools/det-twice.sh`
  (docs/net/replay/REGRESS.md § Determinism). A suspected wobble is first a run-args diff: compare the
  `repro:` lines of both report.txt (`RSF_REGRESS_SERVER`, `SHADOW_EXTRA`; the "join frame 236 vs 254"
  was `+rsf.framegrid 1` vs default: research/determinism-handover.md § 1).
- Wave timeouts (ERROR, killed at 600 s) are memory thrash, never other numbers; re-run alone.
- A source deadline at or before the last step now drops to the next frame with a `deadline:` validate
  line; a hit is a bug in that source (research/determinism-handover.md § 3). Never give pinned events a
  per-event due ahead of untimed ones queued before them (that hung the replay).
- `porttags progress` verified reads the rev's merge-wave coverage (stable); off master, or before a
  wave ran on it, it warns and falls back to every out/regress/*/coverage.json, which jitters. Quote
  your own gate's: `--coverage last-<worktree>-<pid>`.
- A capped `timeout N bash -c 'until…'; next` exits 0 through `next`: read the job's own rc line before
  touching the tree.
- Puppet replay: a pinned delivery is vanilla's per-viewer `SendAsSnapshot`; steps with a send frame
  (`sf`/`stt`) are moved onto it by `puppet::pin_to_frames`, the rest keep their stamps. Never snap
  them to a grid by phase (research/capture-handover.md § 1, research/core/snapshot-order.md).
- Mount pins: a pin belongs to the request whose handling frame (`after`) precedes it; a fixed window
  let an early refused request take a later mount (research/net-handover.md § Mount pins).
- Shadow/side state for a host lives in a thread-local or an existing component, never a new Resource
  (research/ai/livestock.md § Shadow mode).
- Vanilla gates that compare `Time.time` as f32 take no epsilon; `Mathf.Clamp(int)` lets min win
  (rsf-unity `clamp_int`, not Rust `clamp`).
- A Ballista without mount points recurses GetDriver ↔ GetMounted in vanilla; ours returns none.
- Save rotation is `eulerAngles` only, many-to-one: GetNetworkRotation needs the kept quaternion.

## Open, across systems

Round-8 items, each from its handover:
- research/capture-handover.md: train spline refs (`{"spline": path}`): tap rebuild, recapture
  `data/vector-probes/{trains,server/veh-trains}.toml`, map path → truth spline index (§ 4). clocks3-loot-s30
  uid 32037 stays stream-inferred; StopBeingRotatable never fired (needs a DoRotation capture; § 2).
  Silent bites: herd-distress soreness and a missed first bite before a silent one (§ 3).
- research/net-handover.md: 79 mount entries without a frame grid and 7 with `after`-less pins keep the
  1 s window (recapture frame-stamped). SnapshotQueue order: model vanilla's HashSet slot array + free
  list (9 pairs on gather-herd3-r3 / gather-herdjoin3-r4). Phase-path entries with per-frame rt: recapture
  with the gather tap for pinned update frames. ai8-herd 31029 extra ordered copy and frames-herd-r9
  queued-pose sends: the update frame (two tried fixes reverted, § ai8-herd).
- research/determinism-handover.md: optional memory-pressure budget for wave timeouts (harness).
- research/vehicles/exact-pass.md § Wire pass: BaseBoat/Kayak ServerInit (~40 unmodelled fields),
  CheckDriftToShore boats#10/#11 rider restore, BaseCardGameEntity.PrePlayerDismount, PlayerMounted,
  HasDoubleSaddle (no entry), modular-car seats' virtual VehicleParent, DPV SendClientUpdate, the 148
  rsf-vehicle XEnv ports, SetMaxHealth's 4 stores, RidableHorse.SetSeatCount.
- research/ai/livestock.md § Open: `+rsf.livestock.live` (9a343a982) is opt-in; open are a player hit vs
  the FSM work queue (needs a player-hit capture), suspected pin gaps (8 pairs), 12681's phase, predator
  timing 12683, TickCondition on the pinned needs path, GetBrainsInSphere mate order.
- research/core-bench-handover.md: the 7 bare property tags (claim with rename), BaseEntity.ResetState,
  PlayerLoot.AddContainer; recaptures: neighbour-less block, player-less weapon, saveless nodes, a child's
  parent node, a loaded bag with deployer/favourite/compass; ours: keep the Transform quaternion, SetHealth's
  13 OnHealthChanged overrides, `swimmingState`.

Standing:
- Behaviour pushes that replace inline server code with the ports: turrets (autoturret/), doors,
  racks, vehicle mountable/health `*_port.rs`, swimming-NPC leaves (no host yet).
- Disk-load and spawn scenarios for code no entry reaches: Door.PostServerLoad, CH47, Bradley (no
  vector harness yet). Pattern: data/scenarios/ovens-load.txt (load), io-persist.txt (a Save:
  `vector::save_this` when the fn takes a class part).
- Unpinnable in-window predators (no tap `spawn` prefab): ai11-critters, ai8-roam, events27-halloween,
  gather-cooldown, vehicles-samdip2. Recapture, as the -r4 windows were (research/ai-handover.md § fix-npc-spawn).
- Core leftovers (skip-only vectors, load gaps, TriggerParent sleep gate): research/core/core-vectors-r6.md
  and bench-gaps-r6.md, § Open.
- Tooling: pin `progress` to one run's coverage; dedupe via `porttags dupes`. Every tag resolves
  (Unity/Clans/mscorlib in the ledger since fix-ledger); lint fails on any that doesn't. A run-dir lease
  so prunes skip in-flight comparisons (fix-benchinfra).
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

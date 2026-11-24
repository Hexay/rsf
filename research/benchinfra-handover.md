# Bench and regress tooling handover (fix-benchinfra, round 8, 2026-11-23)

Three tooling gaps from round 7, one push each.

## 1. Gen2 brains in the vector bench (pushed ca7258624)

- `crates/rsf-server/src/vector/gen2.rs`: at boot, rsf.ai's `data/ai/prefabs-26139947.jsonl` and the
  m2 save's navmesh (`out/m2-26139947/proceduralmap.1000.12345.289.sav.navmesh`, `RSF_RUSTNATIVE`
  else the install's lib) load into `BenchAi`. They are lent as `Ai` only to a vector that records a
  SenseComponent, RustNavMeshAgent or NPCNetworking node, or that calls a `Rust.Ai.Gen2.` fn. Other
  vectors see no `Ai`, so their outcomes can't move. `scope::restore` takes it back.
- `animal/brain/vector.rs`: `attach` gives each pre animal of a covered class a brain through
  `give_brain` (split out of `attach`; the live path is unchanged). Field set/read go by
  (component type, field), not by `_components.<i>` (which differs per prefab). Fields:
  SenseComponent Target, lastTargetTime; RustNavMeshAgent currentSpeed, sprintSpeed (speeds[4]),
  overrideDirectionWS; NPCNetworking `_agent.desiredSwimDepth.currentValue`. Reads are a snapshot
  taken after the call (`gen2::observe`), because `Excl<Parts>` allows no `&` access.
- `animal/brain/sense_component.rs`: `find_target(world, e) -> Option<bool>` and
  `get_eye_transform(world, e) -> Option<[f32;4]>` are `#[hit]` wrappers with hand invokers. A host
  without a Brain skips the vector instead of answering false. `desired_swim_depth` is untraced.
  GetEyeTransform calls the traced FindTarget first (FindTargetLKP), then `Sight::find_lkp`. Parts
  are lent through `brain::with_parts`; call these outside the brain's tick.
- `Host::find_target` (host.rs) keeps the same tag for the FSM guards: it is a different path
  (clears via the tick's cached facts).
- Statics: `SenseComponent.lookBehindDotThreshold` / `lookDistanceThresholdSq` (rsf-ai sight.rs
  constants), `PlayerEyes.DuckOffset`. Excluded: `SenseComponent::observer*` (a cached cast).
- Limits:
  - A vector with a Target and GetEyeTransform on its path skips. The tap writes SenseComponent
    `players`/`attackers` as null, so FindLKP's memory can't be rebuilt. The fix is a tap encoder
    for the memory dicts plus a bench loader into `Sight.memory`.
  - Classes outside data/ai (Wolf2: its FSM isn't ported; ScientistNPC2; Jellyfish) get no brain.
  - Jellyfish's host `currentSpeed` (SwimmingNPC) has no setter.
- Proof:
  - Bench, master a08ae153e vs 813ee8d74, 2490 vectors: FindTarget 7 went skip→pass, GetEyeTransform
    2 went skip→pass, and 4 stayed skip with a new reason. Nothing else moved
    (out/benchinfra/logs/o-{base1,mine1}.txt). Shuffle seed 7 clean.
  - Byte A/B over 204 entries:
    - Control master vs master: identical.
    - master vs 813ee8d74: only coverage.json differs. hits are identical; `instrumented` goes
      5442→5443 (out/benchinfra/logs/ab-{control,push1}.*).
- fix-livestock wires NPCNetworking.Tick on these fns (Inputs in vanilla order: eye, depth, target).

## 2. ab-bytes ERROR causes (pushed 80195ec08)

- `tools/ab-bytes.sh`:
  - A missing binary exits 2 up front.
  - Run dirs are collected from non-ERROR lines only. An ERROR line's `(see …log)` used to be taken
    as a dir.
  - An entry with no dir prints each side's verdict. For ERROR it adds `cause`: `timeout: …` when
    the log has `regress: timeout`, `panic: <panicked at line> <message>`, else the verdict plus the
    log's last line. A spawn failure (no log) prints the verdict text.
- Proof: a replay wrapper with `--timeout 1` gives two `b ERROR: timeout: replay timed out after 1 s`
  lines (out/benchinfra/logs/ab-err.log). The panic and other-error paths were checked on synthetic
  logs. A master-vs-master control on two entries is identical.

## 3. Prune leases (c10ba5ead + 84144840a)

- Design (`tools/replay/src/regress/lease.rs`):
  - `RSF_REGRESS_LEASE=<pid>` makes `replay_in` write `<run>/.lease` = the pid right after it
    creates the dir. That covers the whole window from the run to the diff/copy, including the gap
    after `regress run` exits.
  - `prune_entry` skips a pid group (dir + `.log`) while any of its dirs holds a lease that names a
    live pid and has an mtime under `TTL` = 24 h. The TTL handles pid reuse and hung holders.
  - A leased run still fills a `keep` slot.
  - Release = rm `.lease`, or the holder exits.
- Holders: ab-bytes.sh (`$$`, and its EXIT trap removes the leases), det-twice.sh (until it moves the
  dirs), regress-keep.sh (until its copy). Binaries from before this change ignore the env (no lease,
  same as before).
- Not changed: out/coord/merge-batch.sh keeps `--keep 3`. Its prune now honours leases, so the wave
  script needs no diff.
- Proof:
  - `prune::tests` (live/dead holder, stale lease, keep).
  - An e2e check with the real binary on a scratch store: a live holder's leased dir survives
    `regress prune --keep 0` and goes once the holder dies. A real run writes `.lease` = the holder
    pid (scratchpad benchinfra/lease-e2e.sh).
  - Byte A/B, 204 entries. Control 80195ec08 vs itself: identical. 80195ec08 vs c10ba5ead:
    identical, coverage.json included (out/benchinfra/logs/ab-{control3,push3}.log).

## 4. Build slots for every local rsf_server compile (0098dfd88)

- Cause (wave 126 stall): fixgate and prepush already held slots. The third rustc came from a bare
  `cargo test`/`cargo check` (the brief's test line, and ad-hoc iterating), which took no slot.
- Fix: `tools/rustc-wrap.sh` (the repo's rustc-wrapper) runs every `--crate-name rsf_server` rustc
  under `tools/locked.sh build`. Inside a slot holder it re-enters, so a locked job's compile costs no
  second slot. Merges keep priority: a gated rustc yields like any non-LOCK_PRIO build request, and the
  wave's own rustc re-enters its slot. Buildbox jobs skip the gate (remote-build-host.sh sets
  `RSF_RUSTC_SLOT=remote`).
- Other bypasses closed: fixgate's buildbox-lost fallback ran cargo locally under a *remote* slot. It
  now queues for a local slot. The gate passes `REMOTE_SLOTS=0`, so a remote hold never counts as a local one.
- Deadlock guard: a bare cargo waiting in the gate keeps its build-dir lock. A locked cargo in the same
  worktree then waits on it while holding a slot, and two of those would hold both slots forever,
  waves included. To prevent it, the gate passes `LOCK_SAME_TREE=$PWD` and locked.sh grants at once
  (before queueing and on every wait pass) when a slot holder's cwd is inside that tree, so one
  worktree counts as one holder. Option (b) was rejected: locked.sh taking cargo's build-dir flock
  would block that holder's own cargo child.
- Proof: tools/slot-test.sh runs 3 builds of a crate named rsf-server, with rustc
  slowed by 15 s, against private lock copies. One build runs inside a holder and two are bare.
  Results from ps sampling at 0.5 s: gated, max 2 at once (the third started at +15 s); control with
  the gate off, max 3. Deadlock case, with both slots busy, a bare cargo in w1 gated, then two
  LOCK_PRIO locked cargos in w1 taking both slots and blocking on w1's build dir: 0098dfd88's
  locked.sh is still waiting after 90 s, and this tree's completes in 17 s. Byte A/B over 204 entries, comparing 321d1dfcb's archive with a bare local
  build at 0098dfd88: control identical, A/B identical (out/benchinfra/logs/ab-{control5,slots}.log).

## 5. One local rsf_server rustc at a time (fix-heavyslot)

- Cause (2026-11-23): two slot-legal rsf_server compiles (fix-tapprobe's prepush, fix-livestock's build),
  12–14 GB each at opt 2 in the 32 GB scope, drove memory.pressure full to 26% and slowed every job 8×.
- Fix: `tools/rustc-wrap.sh` takes the build slot (as before), then `tools/locked.sh heavy` (out/.heavy.lock,
  `HEAVY_SLOTS` default 1) for every local rsf_server rustc, re-entered slot or not. Order is always slot ->
  heavy and only a rustc holds heavy, so the heavy holder never waits on anything: no new deadlock.
  heavy has no same-tree grant (locked.sh refuses it, rustc-wrap clears LOCK_SAME_TREE), so two trees, or
  two cargos in one tree, never compile rsf_server together. No merge yield on heavy (a yielding holder
  would idle its slot while the merge waits for one); LOCK_PRIO tickets still queue first. Buildbox jobs
  (`RSF_RUSTC_SLOT=remote`) skip both. Cost: a slot holder waiting on heavy idles its slot meanwhile.
- Remote preference: `tools/rcargo.sh` (fixgate's rcargo, shared): on an RBUILD_SLOT it runs
  remote-build.sh, 74 -> local slot. prepush's job runs `RBUILD_PREFER=remote LOCK_REMOTE_OK=1` through it;
  the brief's cargo-test line gets `RBUILD_PREFER=remote` (builds there, tests run here).
- Proof: tools/slot-test.sh (peak from the slowed rustc's own stamps; no pgrep), out/heavyslot/slot-test.log:
  gated (holder + 2 bare trees) 1, held (2 holders) 1, other crate (2 holders) 2, gate off 3, 994b0daf5's
  gate (2 bare trees) 2; deadlock-old DEADLOCK at 90 s, deadlock-new completes in 18 s.
- No byte A/B: no build input changes (tools/ and docs only; rustc args unchanged).

## Files read

- crates/rsf-server/src/vector/{mod,scope,fields,part,callees}.rs: the bench build/observe loop; part
  fields are exact path strings (`_components.<i>.<f>`).
- crates/rsf-vectors/src/check.rs:130-254: compare; call args compare only on keys vanilla
  recorded, and a null ret is not compared.
- crates/rsf-port/src/lib.rs: `#[hit]` trace `ent` = the first Entity param; `vector = path` = a hand
  invoker.
- crates/rsf-server/src/animal/brain/{mod,host,sight}.rs; rsf-ai sense/query.rs, vision/sight.rs.
- out/decomp/…/Rust.Ai.Gen2/SenseComponent.cs:576 FindTargetLKP, :704 GetEyeTransform, :1358 FindTarget.
- tools/replay/src/regress/{prune,run,rundir,child}.rs: prune keeps newest `keep` pids + live pids;
  timeouts append `regress: timeout` to the per-entry log.

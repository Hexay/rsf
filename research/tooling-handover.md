# Replay / probe tooling handover

Worktree convention /srv/agents/work/rf-toolN. Every tool3–tool9 pass is merged and documented: REPLAY.md § Which
tool, § Regression set, § Outcome cache, § Wave attribution, § Draw log, § First divergence, § Watch, § Spawn
stream; PROBES.md § Trace, § Reading records. Pass history: `git log -p -- research/tooling-handover.md`.

Work comes from `task port:queue` (callees first, `--ready`); ai, vehicles, electricity first. Divergence
tooling serves merge-blocking regressions only, so build a tool when a blocked merge needs it, not ahead.
Branch from origin/master, keep branches big, land in batched merge waves. Measure with `porttags progress --merges`.

## Start here

No tooling line is running. Pick from the queue only when a port or a blocked merge wave asks for it.

## Live queue (useful to port work)

1. Probe coverage of ported fns: much of `hit_only` (AutoTurret.SetTarget/TargetTick, Elevator.*,
   DigitalClock.RPC_SetAlarms, …) needs `#[port]` per fn; a blanket `#[hit]` → record would move
   data/probes.toml regress probes≠. ~18k vanilla `FoodSpoilingWorkQueue.DeductTimeFromFoodItem` records per io
   window are unported and stay unarmed. Liquid splash `<class>.WantsSplash`/`DoSplash` are not in `trace::names()`.
2. rsre PortTags.cs (ledger) truncates tags at `+`: selective-gate coverage of `+` ports is incomplete.
3. Vanilla probes are fixed at `repro up` (Harmony patches at mod load): an RCON `rsf.probes <file>` re-patch
   would save a ~55 s restart per probe change.
4. Vector harness gaps: live `this` = first FindObjectOfType only (no all-of-type selector); no per-row entity
   spawn (`this = { spawn = prefab }` + reset) for MortarOracle-style oracles.
5. tools/replay/src/main.rs is over 300 lines: split.
6. Sense-memory recapture (from fix-tapprobe): the old Target vectors (GetEyeTransform ×3 incl. Wolf2,
   NPCNetworking.Tick #4784) predate the sense keys: recapture with npc-networking.toml beside wolves/bears.
   `replay probes-gen --vectors npc-networking` drops observer/observerResolved and resets cap (the toml was
   hand-edited with only the include.txt keys).

## Non-AI first partings in AI entries (for their owners)

`replay randdiff out/regress/<e> <run dir>` (fix-randlog-ent: animals ours never ran skipped) on every ai* entry,
master 65dbb34ec + fix-randlog-ent. The first parting is never an animal site:

| site | entries | what | ours |
|---|---|---|---|
| `ServerMgr.FindSpawnPoint` (15–45 draws) | ai5-roam, ai5-roam-warm, ai6-roam, ai7-roam, ai8-herd, ai8-hunt, ai8-roam, ai8-roam2 | vanilla draws, ours never does | `world/spawn.rs`, `entity/respawn.rs` |
| `DoTick/NPCVendingMachine.Refill` | ai9-bears, ai9-wolves, ai9-wolves-pose, ai10-critters, ai11-critters | vanilla's jitter draw, ours never does | `deployable/display/vending_load.rs:147` |
| `DoTick/ItemBasedFlowRestrictor.TickPassthroughItemDecay` | ai12-critters (−3.1 s), ai12-hunt (−1.6 s) | ours draws call 0 early | `io/fuse.rs` |

## Passive-gather bench gaps that need a recapture (capture side, not ports)

| known.txt fns | cause | fix |
|---|---|---|
| `HeldEntity.Save`, `BaseProjectile.Save`, `ResourceEntity.Save` (createdThisFrame) | rsre marks `BaseNetworkable::creationFrame` `Saved` (a Save reads it; `tools/rsre/Packet/FieldFacts.cs` Saved()), but only the `!forDisk` bool is saved, so the probe never records the frame; vanilla's msg has field 100 = true | `*.Save state creationFrame` in include.txt (the bench setter exists, `vector/fields.rs`), recapture those fns |
| `OvergrazedArea.IsOvergrazed` (ret true, ours false) | `DepletedArea.GetAtPosition` reads the static `DepletedGrid`; no root captures it, so `pre` has no nodes | a `roots` / `graph` include for DepletedGrid's areas, recapture |
| `OvergrazedArea.MarkOvergrazed` (ret = vanilla's net id, ours 1031) | the ret is vanilla's next `Net.sv` id, which no vector records | record the next id as a static (and seed ours' allocator from it), or compare a spawned ret by prefab |
| `BaseCorpse.ResetRemovalTime` r2#106086/7, r2#1417481/2 (corpse.parentID) | the pre save holds `corpse.parentID` of the dying animal (alive until its 0.5 s Kill), which is no graph node, so ours' Save drops it (`combat/corpse.rs` save: parent not in NetIndex) | `BaseCorpse.* graph parentEnt` in include.txt, recapture |

## Parked (hunt tooling; pick up only for a merge-blocking regression)

- wave-attrib: no run dirs kept; bisect on pins ending in a master merge; 3 conflicting steps in gf24 batch 27.
- firstdiv streams: watch, probes, invoke registrations.
- Captures with frame records (`clock_ticks.frames`) could run `+rsf.framegrid` by default (free-clock frames are
  packet-driven, sub-frame phase unmodelled; see gatherfarm-handover.md).
- Burst pairing pairs leftover corpses up to 55 m apart (itemact-consume-s5): check a distance cap.
- Probe-time offset (repro-io29/r3: vanilla RunConveyor at 112.3 s vs ours 119.6 s on the pins' clock): suspect a
  pin reading probe.jsonl unwarped, or `g.origin()` vs `start_clock`.
- Smaller: Oxide-ref RSF_WATCH; trace arg fields (item name); plugin hook-caller Rust call site; FSM tick times in
  statediff; probe early-init trap; `statediff --ab` on a real moved entry; `repro run --probes` live; bigmap
  spawngroups truth; NavTap load-time only; IsGod 8 vanilla vs 4 ours.

## Gotchas

- Ours' `#[hit]` traces carry no `ent`/`user`: `when.ent` can't select them (use `within` or args). Param names
  differ across sides (ours `rate` vs vanilla `fRate`): `when.args` is per side.
- Ours' FSM labels may not equal vanilla's `FSMStateBase.Name` (rsf-ai `WaitForNavmesh` vs `WaitForNavMesh`).
- Vanilla watch samples after ServerMgr.Update: expect ±1 frame.
- A killed rustc can leave a librsf_server rlib with undefined `anon.*.llvm` symbols:
  `cargo clean -q -p rsf-server --profile sim`.
- A fresh boot's livestock start at conditionUnsentHealth 0 with no GrazedCells: a window needs a warm daytime
  window before it (`console env.time 10`, `box`, `wait 240000`).
- Regress cache key hashes every `RSF_*` var (less RSF_REGRESS_KEEP/RSF_COVERAGE); `RSF_REGRESS_SERVER` adds
  server args to regress replays.

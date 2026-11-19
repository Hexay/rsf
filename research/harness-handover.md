# Port harness handover (harness2, 2026-11-19)

Design: research/port-harness-design.md (§6 = user decisions). Branch `fix-harness`. Previous
handover's items 1–4 are done; capture side: research/harness-capture-handover.md.

## State

`tests/vectors.rs`: pass 28, known-fail 7, skip 0 of 35 (shuffle seed 7 agrees).

| fn | pass | known fail | cause |
|---|---|---|---|
| CCTV_RC.SetLookingAtPoint | 2/2 | — | |
| MiningQuarry.EngineSwitch | 5/5 | — | |
| BaseCombatEntity.DoRepair | 11/15 | #2 #15 #17 #19 | BuildingBlock `modelState`: vanilla 0 for an isolated stone foundation, ours' FoundationSide tests give 15 (`building/skin/conditions.rs`); vanilla's FindLink must miss there — probe `ModelConditionTest_FoundationSide.DoTest` |
| AutoTurret.IdleTick | 8/10 | #1 #131 | harness: saved nodes carry only the save's euler; NPC turrets' real quaternion ≠ Euler(eulerAngles) by ulps. Fix: capture `transform.rotation` for save nodes, set `StoredRotation` from it |
| CodeLock.TryUnlock | 2/3 | doors#2 | vanilla clears Locked, ours keeps it: not traced (whitelist / `can_interact` / RESERVED11) |

`data/vectors/server/known.txt` lists them (reported KNOWN, test green; still fails for
`porttags select`). Drop a line when it passes (the test says so).

Real port divergence found and fixed: `BasePlayer.Command` on a bot (`IsBot`) runs `BotCommand`,
which sets IsDeveloper|IsAdmin (`entity/rpc.rs` `raw_command`) — vector repair#0.

Harness fixes this session: awake player records load awake (`persist::sleeper::LoadAwake`, bench
only); lockstep `StartFrame` re-based so `Time.time` = pre's clock; `spawn_records` runs the boot's
child steps (link, colliders, `children::restored::spawn_for_records`: quarry children);
statics resolve through convars.json `source` (`ConsoleVars::name_of_source`); exclude.txt read
by the harness (`vector/statics.rs`, node fields by name, statics by `Type::field`; gotcha: a
`Class::*` glob must not match node fields — it hid every field once); field registry allows
one path per several types; readers: quarry consts + `pendingWork`, `lastAttackedTime`, `ioType`,
turret `nextIdleAimTime`/`targetAimDir`; IdleTick hand invoker (`autoturret/vector.rs`).

Callees (step 2): `vector/callees.rs` arms every probed fn as `+rsf.trace` does and records depth-1
calls into `Observed.calls`; compared by `check::compare_calls`. No pilot vector records callees
(the generated tomls probe one fn), so it is exercised but vacuous until probes-gen adds callee fns.
Limit: `probed` is the union over all vectors, not per capture.

run7 result: 28 pass / 7 fail, the two shuffled orders agree (no leak); the test still failed because
known.txt parsing split at the `#` in `server-turrets#1`. Fixed in the working tree (split at
" # "), not built yet. So ALL step-2 code is uncommitted WIP: rebuild, confirm green, run the full
clippy set, then commit.

## Measured (edit → result)

`harness-run2.sh` (scratchpad): rsf-server body edit → test binary 78–132 s when the build lock is
free (264–399 s queued behind other agents), test run 0.7 s (bench boot 0.6–0.9 s). Regress loop
not measured this session.

## WIP (uncommitted only if not in the last commit; check `git status`)

- Decision 1: `porttags select --vectors <status>` prints `VECTORS` (no regress) when every changed
  tag passes ≥ 2 vectors with no fail/skip (`tools/porttags/src/vectors.rs`); tests/vectors.rs
  writes `RSF_VECTORS_STATUS`; `tools/fixgate.sh` wiring (export the status path, skip regress on
  VECTORS). Not run end to end through fixgate yet.
- Decision 2: `porttags lint` fails a new port tag (absent at merge-base) that the census
  (`out/census/*.json`) calls and has no `data/vectors/server/**/<tag>.jsonl`, unless a commit
  trailer `Vector-Skip: <T.M>: <why>`.

## Next

1. Run fixgate once on this branch: lint (decision 2) must pass here, select must print VECTORS for
   a diff touching only passing fns (e.g. a comment-free body edit in `cctv_aim.rs`).
2. Docs: REPLAY.md § Selective gate (VECTORS, K=2), PROBES.md § Vectors (server harness, known.txt,
   exclude rules), one line in FIX-AGENT-BRIEF (Vector-Skip trailer).
3. The three known causes above; capture `transform.rotation` for save nodes.
4. probes-gen: add the ported callees of a fn to its toml so `calls` are non-empty.

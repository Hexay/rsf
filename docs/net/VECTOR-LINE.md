# The vector line

Parity one fn at a time, judged offline in seconds: take a port whose vanilla calls are recorded, make
it pass them, and ship it with `tools/ship.sh --vector`. That ship has no per-push A/B. Whole-world
replays run once a night, as one wave and one re-pin. Rules: FIX-AGENT-BRIEF.md. Vectors, probes and
captures: PROBES.md § Vectors.

## Queue

`python3 tools/vector-queue.py` (≈1 min; the first run indexes the vanilla captures under out/) writes
`research/vector-queue.md` and `out/vecfirst/queue.tsv`. The queue holds every covered census method
that doesn't pass its vectors (porttags' rule: at least 2 pass, no fail, skip or fail-unmodelled). Rows
are grouped by the system of the port's site and ranked by vanilla calls in the det census replays,
then by census calls. Buckets:

| bucket | means | first step |
|---|---|---|
| a | recorded calls exist and the test fails, skips, is fail-unmodelled or isn't run | fix the port or the bench |
| b | a probe exists, but no capture recorded a call, or the fn passes with fewer than 2 vectors | recapture on its scenario (`tools/vectors-run.sh`, `SYSTEM=<probe toml>`) |
| c | no probe | `replay probes-gen --vectors`, add a scenario line, capture |

Take the top unowned `a` row of your group. Its `status` column names the kind of work. `extract`:
run rsf-vectors' `vectors` on the named capture into a private dir, check it with `RSF_VECTORS_DIR`, then
install it (PASSIVE-CAPTURE.md steps 3-5).

## Triage

`tools/vector-triage.py <server log> out/vecfirst/ef` classes every non-passing vector, and through it
every known.txt line. The server log comes from the rsf-server bench run with `RSF_VECTORS_ALL=1`; the
ef logs are vector-queue's. It writes `out/vecfirst/triage.tsv` and must run before vector-queue,
which reads it for its `class` column. Its stdout ranks the bench and capture causes by the fns each
one is the last blocker of.

| class | means | who |
|---|---|---|
| port | ours wrong or missing: values, callees, save shape, fused fns, math-chain ulps | the vector line |
| bench | the harness can't stage the pre state or read the result | a plain ship to the bench |
| capture | vanilla's record lacks what the check needs | fix-autoprobe (probe encoder, recapture) |
| design | a kept gap | listed, not worked |

Rules run in this order: `tools/vector-triage.overrides` (hand triage), the known.txt reason's words
(legend codes resolved), then the fail message's shape. When the rules misclass a line, add an override.

## Per-fn loop

1. **Run its vectors.** rsf-server: `tools/fn-check.sh <T.M>`, seconds, no build (FN-CHECK.md). When it refuses:
   `RSF_VECTORS=<T.M> RSF_VECTORS_ALL=1 cargo test --profile sim --no-default-features -p rsf-server --test vectors
   -- --nocapture`. Engine-free crates:
   `cargo test -p rsf-<crate> --test vectors -- --nocapture`. Each first failure prints its vector's `src`.
2. **Find the first mismatching call:** `task stepdiff -- <T.M> --input data/vectors/…/<T.M>.jsonl#<src>`
   (STEPDIFF.md). On a `skip`, the reason names what's missing, usually a `pre` field ours can't set.
   Add the setter or the decoder; never loosen the compare.
3. **Fix the port** at its `/// port:` site. Work from the packet and the decompile (WORKFLOWS.md § 1),
   not from memory. An unported callee gets ported, not approximated.
4. **Repeat until the fn's vectors pass**, with 0 skip and no `known.txt` line. Then run
   `tools/vector-check.sh out/<you>/vc` once: it runs every vector test, so a caller you broke shows up as
   a lost pass against the wave baseline.
5. **Ship:** commit, then run `tools/ship.sh --vector` in the background and forward its last line.

## What counts as fn-local

The rule is `porttags fnlocal` (tools/porttags/src/fnlocal.rs). It is conservative by design: when in
doubt it stops. A diff is fn-local when all of the following hold:

- Every changed code line, on either side, sits inside the body of a fn carrying a `/// port:` tag.
  Changed tests and comments are ignored. Docs, research, `data/vectors/` and `data/vector-probes/`
  may change too.
- No changed fn is a lifecycle, scheduling, spawn or send method: ServerInit, PostServerLoad, Load,
  InitShared, Spawn*, Kill, DoServerDestroy, Update and FixedUpdate*, anything with Invoke or Schedule
  in its name, SendNetworkUpdate*, ClientRPC*, SetParent.
- No changed line names an invoke, schedule, spawn, kill or destroy, a network send or broadcast, ECS
  structure (`commands`, a resource, `entity_mut`, `.insert::<`/`.remove::<`), a physics call (forces,
  velocities, rigidbodies, PhysX, raycasts or overlaps) or a HashMap or HashSet.
- Nothing changes under shared, ordering, net, physics or harness code: rsf-physics, rsf-physx,
  rsf-unity, rsf-net, rsf-raknet, rsf-proto, rsf-port, rsf-vectors, rsf-nav, rsf-map and the other crates
  on the `DENY` list, rsf-server's spawn, populate, schedule, sim, clocks, persist, conn, emit, net,
  physics, probe, rand and vector modules, `tools/`, and any data or build file.

Editing the note after an unchanged `/// port:` tag is fine; changing the tag or an attribute is not.

Then each changed port fn needs a proof in the combined status (tools/vector-status.py), checked by
tools/porttags/src/fnproof.rs:

- it passes: at least 2 pass, no fail, skip or fail-unmodelled; or
- it improved: it passes strictly more than in the wave baseline, with no new skip or fail-unmodelled.
  Its remaining fails must be known.txt lines, and no fn anywhere may lose a pass (the bench fails on
  that); or
- it's a caller: every changed line only calls a changed port fn that has a proof, or is a bare brace.
  Use this when splitting a fused port to vanilla's shape changes the call site too.

A fn with no vectors and no proven callee stops the ship: a change only vectors can prove needs vectors.
On a base branch that hasn't landed yet, fnlocal against origin/master also sees that branch's diff, so
ship --vector from master or a landed base.

## Fall back to replay

Use plain `tools/ship.sh` (or `--det` for det progress) and let the wave judge when:

- fnlocal stops it. The stop line names the reason; widening the rule is main's call, not a ship's.
- The bug is ordering or interaction: which fn runs first, invoke jitter, a component insert or
  remove, a sort tie, a hash walk, or the boot. Those come from the det queue (DET-LOOP.md) and need
  `tools/det-twice.sh`.
- The fn's vectors pass but a replay still diverges at it. Then the cause is in its inputs or its
  caller: read the calldiff report.
- The port's result feeds a send, a spawn or physics that no vector records.

The nightly wave still replays every fn-local ship. A mover there comes back as `MOVED <branch>`, as it
does for any branch (MERGING.md § Declared entries).

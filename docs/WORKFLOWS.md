# Agent workflows

One playbook per job: fastest tool, step order, and why. Rules live in docs/net/FIX-AGENT-BRIEF.md only.
Measured basis: research/iteration-speed-2026-11-24/REPORT.md, research/speed/iteration-2026-12-04.md.

## 1. Port a method

1. **Packet first.** `task rsre -- packet 26139947 <Type.Method>` → `out/packets/26139947/<Type.Method>.md`:
   the callee closure with decompile `file:line`, ported (our `file:line`) / pinned / unported, fields read
   and written, RNG draw sites, convars (tools/rsre/README.md § packet). Order: `task port:queue -- <T.M> --ready`.
2. **Handover's files-read map** (`out/<area>/handover.md`, else `research/<area>-handover.md`): path:range → fact
   lines a predecessor already paid for.
3. **Then grep narrowly:** ranged reads at the packet's `file:line`, Grep for a named fn. No `grep -n | sed -n`
   chains across crates, no whole decompile files.
4. **Transcribe, don't re-derive** (brief § Breadth pass).

Why: one packet read replaces 20–40 greps, and every grep result stays in context all session.

## 2. Proof by change class

`porttags select --base origin/master` (REGRESS.md § Selective gate) maps a diff to the regress entries whose
coverage holds a changed tag, plus `rng_canary` entries, uncovered entries and entries whose toml changed.

| class | how to tell | proof before push |
|---|---|---|
| docs or handover only | `tools/docs-only.sh <base>` passes | none; handovers ride on the next code push (§ 7) |
| pure or unwired | `tools/ab-needed.sh <base> HEAD` prints `skip: <reason>` (exit 3) | prepush, trailer `AB-Skip: <reason>` |
| engine-free with vectors | `select --vectors` prints `VECTORS` | prepush (its test stage runs the touched crates' vector tests against the baseline) |
| behaviour change, wide or not | `ab-needed.sh --tripwire 10` prints entries (on `ALL`: its coverage picks + 10 tripwire) | byte A/B on exactly those, trailer `AB-Entries`, then prepush; the wave measures the rest |
| order-sensitive | component insert/remove, query shape, HashMap walk, sort ties | the same A/B + `tools/det-twice.sh` on the moved entries |

Steps and trailers: brief § Before pushing. Why:
- **Pure/unwired needs no A/B:** no covered tag is reached, so no entry runs the changed code. The wave's byte
  ratchet (MERGING.md § Byte ratchet) bounces an `AB-Skip` branch that moved bytes anyway. Skip rules:
  tools/README.md § `ab-needed.sh`.
- **No agent full A/Bs; the wave measures movers.** A mover outside your `AB-Entries` lands (ceilings still
  gate) and comes back as `WAVE MOVED <branch>: <entries>`: explain or fix it forward within one wave
  (MERGING.md § Declared entries). ab-bytes refuses a full A/B.
- **A from replay-at, B your own binary:** only the archived merge-base binary hits the wave's A-side cache.
  No A-vs-A control unless a mover is unexplained.
- **Bytes are the bar:** regress PASS misses in-frame reorders (REGRESS.md § Perf-only changes). Quote the
  vanilla line for each intended byte change.
- A comment edit in a crate is not docs-only (MERGING.md § Docs-only waves). `ALL` from a linked crate (rsf-io,
  rsf-physics, rsf-net, `data/`) is a behaviour change unless provably inert (comments, a new uncalled fn):
  say why in the commit body.

## 3. Numeric or native code

Vanilla's answer comes from arithmetic (PhysX, Unity native, float-heavy C#): replay finds the miss hours
later and can't name the ulp. Settle it offline against vanilla's own code.

1. **Exact source.** C#: transcribe the decompile. Native: find the fn in `UnityPlayer.so` (vtable slots,
   symbol strings, `readelf` relocs), port from PhysX 4.1.2 source or lift it (tools/sse-lift). Never from memory.
2. **Oracle against vanilla's function:** a C/C++ harness calls it at its offset over fake inputs
   (tools/unity-native/*.c, crates/rsf-physx `cpp/`).
3. **Random cases bit for bit,** then branch cases as unit tests. Wire only at 0 differ.

Examples: `pruner-order-check` (research/physics/query-order.md § Done), `rsf-physics force-check` and
`closest-check` (research/vehicles/car-sim.md § Pushes).

A ported C# fn that differs: calldiff → `task stepdiff` (the line calldiff prints, when a vector runs) →
fix the named line → targeted A/B + det gate, or optionally a `tools/mono-oracle` proof as an
`Oracle-Proof:` trailer (docs/oracle/STEPDIFF.md). stepdiff never blocks a push.

## 4. A divergence

Dump vanilla's state at the moment before theorising: a theory is cheap to form and expensive to test
through replay; a dump settles it in one repro run.

1. Replay the entry; the first divergence and its `rsf_server::validate` lines name entity, frame, time.
2. Write `data/repro/<x>.txt` rebuilding that moment on your clone; run it:
   `tools/locked.sh vanilla tools/botfarm repro up|run|down` (REPRO.md).
3. Dump with the tap (tools/tap/src/ScenarioPhys.cs): `rsf.dumpcolliders <tag>`, `rsf.noclipat <player> <ref>
   <old local> <new local>`, `rsf.overlapbox`, `rsf.dumpnodes <tag> [path]`.
4. Dump ours at the same moment (`rsf-physics list --detail`, validate log), diff node by node. Only then form
   a theory, and test it with a byte A/B.

Worked example: the magnet crane (research/recapture-handover.md § 4): a dump showed vanilla's magnet at the
Animator's first fixed step, not the prefab pose; too_far 1153 → 10.

## 5. Captures

A capture is expensive to repeat; most re-captures happen because something wasn't recorded.

- **Record everything up front:** every rand site the window draws (RandTap.Sites; check with randdiff), the
  gather clock (`update_frames_by_user`), spawn populations (`spawn.pop`), send frames (`sf`/`stt`), the
  vectors' probes. Check they're in the capture before pinning.
- **Capture privately:** own clone and port, output in `out/<area>/`, truth in `out/truth-stage/<you>/`.
  `regress pin` writes `<cwd>/out/regress/<name>`, which every worktree and the wave share: pin from a private
  cwd whose `out/regress` is your own dir.
- **Installs:** main runs the full A/B against the staged data (`AB_FULL_OK=1 ab-bytes.sh --trial-truth`). Truth: main installs it
  inside the wave (MERGING.md § Truth installs). Other bakes: main copies each file to `<f>.tmp`, `mv`s it onto
  `<f>`, keeps `<f>.bak-<date>`, in a solo wave.

## 6. Waiting and builds

- **Binaries:** `tools/replay-at.sh <sha>` returns `out/bin/<sha>/replay` (every master sha is archived; merge
  bases are). Its builds are few and slow (~10 min remote): ask once per sha, reuse it.
- **One heavy job** = a build, ≤2 replays, one world check or one vanilla.
- A wave failure drops only your branch and comes back as `NOT LANDED <branch>: <check>: <files>`
  (MERGING.md § Retries).
- **Wait on files:** run_in_background and end the turn. For a condition, background a capped
  `timeout N bash -c 'until <cond>; do sleep 30; done'` on a file the job writes, then check the job's own
  rc line (the loop exits 0 on timeout too).
- **Chain, don't babysit:** start the next independent step while a job runs.

## 7. Context

- The window is ~1M tokens, auto-compacting near 967k. Don't stop, hand off or restart for context.
- The handover is the compaction insurance (brief § Handover and report). It's committed with code pushes,
  never as a docs-only push: each docs-only push costs a wave.
- Keep reads cheap: packets over greps (§ 1).

## 8. Agent to agent

When a task, handover or commit names a consumer ("consumer: fix-livestock"), SendMessage that agent with
the sha, what changed and what it should drop or merge. Tell main in your report, not before. Never wait
for an acknowledgement.

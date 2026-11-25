# Agent workflows

How agents work fast, per job: the fastest tool and the step order. Rules live in
docs/net/FIX-AGENT-BRIEF.md; this file is where their reasons are stated. Data behind it: the
2026-11-24 audit (99 agent-hours, 21 agents, 48 merge waves).

Where the time went: 69% of agent-hours were idle waits, led by per-push byte A/Bs (19.8 h, plus
14.7 h of gate holds that queued everyone else), prepush (11.1 h) and cargo (6.2 h). Context went
to call volume, not dumps: grep/cat over source was 46.5% of tool output, and the median agent had
used 129k tokens before its first code edit. The playbooks below cut those three.

## 1. Port a method

1. **Packet first.** `task rsre -- packet 26139947 <Type.Method>` writes
   `out/packets/26139947/<Type.Method>.md`: the target and its callee closure, each with its decompile
   `file:line`, ported (our `file:line`) / pinned / unported, fields read and written, RNG draw
   sites and convars (tools/rsre/README.md § packet). Order the work with
   `task port:queue -- <Type.Method> --ready` (callees first).
2. **Read the handover's files-read map** (`out/<area>/handover.md`, else research/<area>-handover.md):
   the path:range → fact lines a predecessor already paid for.
3. **Then grep, narrowly.** Ranged reads (≤60 lines) at the packet's `file:line`, Grep for a named
   fn. No `grep -n | sed -n` chains across crates, no whole decompile files.
4. **Transcribe, don't re-derive:** same branches, order, constants and float widths. Unity math from
   rsf-unity; anything unclear is `// TODO(exact): <what>`, never a guess.

Why: the packet answers in one read what 20–40 greps answer piecemeal, and every grep result stays in
context for the rest of the session.

## 2. Proof by change class

The bar depends on whether bytes can move. `porttags select --base origin/master` (REGRESS.md
§ Selective gate) maps a diff to the regress entries whose coverage holds a changed tag, plus
`rng_canary` entries, entries without coverage and entries whose toml changed.

| class | how to tell | proof before push |
|---|---|---|
| docs or handover only | `tools/docs-only.sh <base>` passes | none; ride on the next code push (§ 7) |
| pure or unwired | `tools/ab-needed.sh <base> HEAD` prints `skip: <reason>` (exit 3) | named unit tests (≥1 ran) + `tools/prepush.sh`, trailer `AB-Skip: <reason>` |
| engine-free with vectors | `select --vectors` prints `VECTORS` | the vector bench + prepush |
| behaviour change | `ab-needed.sh` prints entries, or `ALL` | byte A/B on those entries + one other, then prepush |
| order-sensitive | new ECS component or Resource, query shape, HashMap walk, sort ties | wide byte A/B + `tools/det-twice.sh` on the moved entries |

- **Pure/unwired: no byte A/B.** When no covered tag is reached, no entry executes the changed code,
  so its bytes cannot move; an A/B there finds nothing and holds the gate. The merge wave replays every
  entry anyway and is the gate. `tools/ab-needed.sh $(git merge-base origin/master HEAD) HEAD` decides
  it from `porttags select`: skip only when no changed tag is in any entry's coverage, each uncovered
  tag is new since the base, and no entry toml changed (tools/README.md).
- **Byte ratchet:** the wave hashes every entry's outputs and diffs them against the previous master
  (`tools/wave-hashes.sh`, MERGING.md § Byte ratchet), so an `AB-Skip` branch that moves bytes bounces
  back to its author at the wave instead of every push paying for an A/B.
- **Docs-only waves** skip build, tests and regress (MERGING.md § Docs-only waves); a comment edit in a
  crate is not docs-only.
- **Behaviour A/B:** A = `tools/replay-at.sh $(git merge-base HEAD origin/master)`, B = your binary
  copied out of `target/`. One control (A vs A) per base sha, not per A/B: ab-bytes caches it
  (REGRESS.md § Perf-only changes). Quote the vanilla line for each intended byte change.
- `ALL` from a linked crate (rsf-io, rsf-physics, rsf-net, `data/`) is a behaviour change unless the
  change is provably inert (comments, a new uncalled fn): then say why in the commit body.

## 3. Numeric or native code

When vanilla's answer comes from arithmetic (PhysX, Unity native, a float-heavy C# routine), replay
finds a miss only hours later and can't say which ulp. Settle it offline against vanilla's own code.

1. **Get the exact source.** C#: transcribe the decompile. Native: find the function in
   `UnityPlayer.so` (vtable slots, symbol strings, `readelf` relocs), then port from the matching
   PhysX 4.1.2 source or lift it (tools/sse-lift for SSE kernels). Never from memory.
2. **Oracle against vanilla's own function.** A C or C++ harness calls the real code at its offset
   over fake inputs: tools/unity-native/physx_oracle.c, oracle_rigid.c, crates/rsf-physx `cpp/`.
3. **Random cases, bit for bit,** then the branch cases as unit tests. Wire only after 0 differ.

Examples:
- **Pruner order** (research/physics/query-order.md § Done): `pruner-order-check` drives the real
  `Sq::AABBPruner`; 65 seeds of 10–20k live objects with adds, moves, removes and build steps: full
  order equal on every query.
- **Rigid force** (research/vehicles/car-sim.md § Pushes): `rsf-physics force-check` runs vanilla's
  AddExplosionForce at 0xda7b60 over a fake dispatch: 100,000 random calls, 0 differ; 7 branch cases
  became `rigid::tests`.
- **Closest point on bounds** (same file): `closest-check`, 2 × 100,000 bodies with 0–11 shapes
  against 0x15b18e0, 0 differ, including a denormals-are-zero case.

## 4. A divergence

Dump vanilla's state at the moment before theorising. A theory about vanilla's internals is cheap to
form and expensive to test through replay; a dump settles it in one repro run.

1. Replay the entry; the first divergence and its `rsf_server::validate` lines name the moment
   (entity, frame, time).
2. Write a repro script (`data/repro/<x>.txt`) that rebuilds that moment on your vanilla clone, and
   run it: `tools/locked.sh vanilla tools/botfarm repro up|run|down` (REPRO.md).
3. Dump with the tap's commands (tools/tap/src/ScenarioPhys.cs): `rsf.dumpcolliders <tag>` (paths,
   layers, world bounds), `rsf.noclipat <player> <ref> <old local> <new local>` (vanilla's
   `TestNoClipping` with its overlaps and recheck casts), `rsf.overlapbox`, and `rsf.dumpnodes <tag>
   [path]` (transform chain, animator states).
4. Dump ours at the same moment (`rsf-physics list --detail`, our validate log) and diff node by node.
   Only now form a theory, and test it with a byte A/B.

**Worked example: the magnet crane** (research/recapture-handover.md § 4, research/physics/query-order.md
§ worlditem-spoil and § Relaunch state). worlditem-spoil forced player 22763 back 1153 times against
vanilla's 24, all after our first NoClip on crane collider (13, 32178). The first theory, overlap
order, was dropped once the decompile showed `TestNoClipping` is order-independent. A repro
(`data/repro/crane-noclip.txt`) ran our four NoClip paths through `rsf.noclipat` in vanilla: no hit at all.
`rsf.dumpcolliders` put vanilla's magnet 3.9 m further out; `rsf.dumpnodes` showed every node equal
except Arm02's rotation and the magnet's offset: ours was the unanimated prefab, vanilla's the
Animator's first fixed step. A truth dump of a fresh crane's per-step poses became a baked sidecar;
the A/B took too_far from 1153 to 10 and crane NoClip lines from 13 to 0.

## 5. Captures

A capture is expensive to repeat, and most re-captures happen because something wasn't recorded.

- **Up front, record everything the window needs:** every rand site it draws (RandTap.Sites; check
  with randdiff), the gather clock (`update_frames_by_user`), spawn populations (`spawn.pop`), send
  frames (`sf`/`stt`), and the probes the vectors need. Check they are in the capture before pinning.
- **Capture privately:** your own clone and port, output under `out/<area>/`, truth staged in
  `out/truth-stage/<you>/`. Pin from a private cwd whose `out/regress` is your own dir: `regress pin`
  writes `out/regress/<name>`, which every worktree and the wave share (a re-pin broke wave 184).
- **Install by script before a solo wave:** A/B every touched entry with the staged data, then a script
  copies each file to `<f>.tmp`, moves it onto `<f>` and keeps `<f>.bak-<date>`. Run the wave with
  that branch alone so any change is attributable.
- **Never overwrite `out/regress` or `out/truth` in place.**

## 6. Waiting and builds

- **Binaries:** `tools/replay-at.sh <sha>` returns `out/bin/<sha>/replay` when archived (every master
  sha is). Its build slots are few, about 10 min per remote build, and 78 builds took 12.8 h of slots
  in one day. Ask for a sha once and reuse it; A/B against merge bases, which are archived.
- **One heavy job at a time:** a build, ≤2 replays, one world check or one vanilla.
- **Iterate** with `cargo check -p <crate>` and single named tests; prepush once, backgrounded, after
  your last merge of origin/master. Prepush runs clippy + the test build (`--quick` =
  `cargo check`, for iterating only). A wave failure drops only your branch (the rest retry) and comes
  back as `NOT LANDED <branch>: <check>: <files>` (MERGING.md).
- **Wait on files:** run the job with run_in_background and end the turn; for a condition, background
  a capped `timeout N bash -c 'until <cond>; do sleep 30; done'` on a file the job writes, then read
  the job's own rc line (the loop exits 0 either way). Never `pgrep`, `tail --pid`, Monitor or
  `echo waiting`.
- **Chain, don't babysit:** start the next independent step while a job runs.

## 7. Context

- The window is about 1M tokens, with auto-compaction near 967k. Agents don't stop, hand off or
  restart for context.
- The handover is the compaction insurance: `out/<area>/handover.md`, updated at every push with
  results, run dirs, staged files, edits in progress and the files-read map (path:range → fact).
- It is committed with code pushes, as `research/<area>-handover.md`, never as a docs-only push:
  half of all commits were docs-only, and each cost a full wave.
- Keep reads cheap: packets over greps (§ 1), tails ≤20 lines, ranges ≤60 lines, no whole JSON.

## 8. Agent to agent

When a task, handover or commit names a consumer ("consumer: fix-livestock"), SendMessage that agent
directly with the sha, what changed and what it should drop or merge. Tell the coordinator in
your report, not before. Never wait for an acknowledgement.

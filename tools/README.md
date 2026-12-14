# tools/

Subdirectories with their own README (rsre, il2cpp, protoschema, shader-oracle) document themselves.
Each script's header holds its usage; this lists the push → wave path.

## Before a push

| Script | Use |
|---|---|
| `fn-check.sh [<fn>]` | while iterating: only the changed rsf-server fns compiled, their vectors run, in seconds (docs/net/FN-CHECK.md) |
| `fn-artifact.sh <sha>` (`fn-artifact-after.sh`: after each landing), `fastloop/{compare,kinds}.sh` | the prebuilt rsf-server it links against; whether its results are the full build's |
| `ship.sh` | finished fix → pushed branch in one backgrounded chain; its last line is the message for main (its header) |
| `rbuild-close.sh` | close this checkout's buildbox ssh masters; never kill an ssh mux by pid |
| `prepush.sh` | once before pushing, backgrounded (its header) |
| `ab-needed.sh <base> <head>` | which entries a change reaches (a diagnostic; no pre-push A/B) |
| `ab-bytes.sh <A> <B> <entry>…` | byte A/B of two replay binaries (docs/net/replay/REGRESS.md § Perf-only changes); `--trial-truth` for staged truth |
| `truth-trial.sh <staged> <out>` | installed truth + staged files as a symlink overlay (docs/truth/TRUTH-EXTRACTOR.md § Trial truth) |
| `ab-classify.py <dir> [<entry> <key> [n]]` | an `ab-bytes.sh` result's ours.jsonl DIFFs by message type/RPC id, or one key's first differing bytes |
| `entdiff.py <dir> [<entry>…] [--show n]` | an `ab-bytes.sh` result's moved Entities sends, closer to or farther from vanilla's (by prefab); the metric for send-path changes |
| `dropcensus.py <ab dir>/b <regress dir> [--show S]` | `pins: dropped` warns over an `ab-bytes.sh --keep-runs` side, counting a pin missing only when ours sent no counterpart (uid, idmap, or same prefab within 1 m) |
| `playerfields.py <regress dir> <run root> <entry>…` | player snapshot field gaps (rot, persistantData, missions, reputation, mounted) on time-paired sends (±50 ms; not k-th, which a missing snapshot shifts) |
| `replay-at.sh <sha>` | a replay binary for a commit: `out/bin/<sha>`, else a buildbox build (2 at once, `REPLAY_AT_SLOTS`) |
| `vector-drops.py` | vector pass drops over all master waves still present today (research/vector-drops.md) |
| `samply-top.py <profile.json> [--grep S] [--top N]` | flat inclusive/self % per fn of a `samply record -s --unstable-presymbolicate` run |
| `bin-archive-traced.sh <sha>`, `traced-at.sh <file>`, `step-filter.py` | stepdiff's build-free ours: a master's `RSF_TRACE_LOCALS='*'` vectors test, out/bin/<sha>/vectors-traced (docs/oracle/STEPDIFF.md § What it runs) |
| `dup-builds.py [--since <unix>]` | build-lock grants (out/.locks.log) that rebuilt a tree another worktree had built; replay-at builds by master/branch sha |

### `ab-needed.sh`

```
tools/ab-needed.sh --tripwire 10 $(git merge-base origin/master HEAD) HEAD
```
`--tripwire N` appends N entries select didn't pick, drawn from the head sha (same head, same draw): a select
miss shows as a DIFF among them. Trailers: FIX-AGENT-BRIEF.md § Before pushing.
Runs `porttags select -v` over the diff. A/B needed: the entry names on stdout (exit 0), so
`e=$(tools/ab-needed.sh B H) && tools/ab-bytes.sh <A> <B> $e`; `ALL` (a linked crate, `data/`, a
changed fn reaching no port fn) lists every entry. Not needed: `skip: <reason>` (exit 3) when no
changed tag is in any entry's coverage (a canary counts only if its coverage holds one) and no entry
toml changed: tests, tooling, unwired breadth ports, and comment/doc-only edits outside rsf-server
(same tokens, `porttags/src/comments.rs`; rsf-server's `#[hit]` reads its doc tags). A tag in no coverage that already existed at
`<base>` (newly instrumented) forces ALL. A diagnostic: agents don't A/B before pushing (FIX-AGENT-BRIEF.md);
the wave's byte ratchet (docs/net/replay/MERGING.md § Byte ratchet) shows any entry it moved after all.
`data/` paths no replay opens (`data/replay-unread.txt`: repro scripts, botfarm scenarios) select nothing and
stay out of the regress cache key.

A full (every-entry, A ≠ B) `ab-bytes.sh` exits 2 unless `AB_FULL_OK=1` (main only: installs; agents A/B the
`ab-needed.sh` set and the wave measures the rest). With it: one per pushed HEAD, recorded in
`out/ab-full/<branch>@<sha>`; another exits 2 unless `FULL_AGAIN=1`, which logs `full-again` to `out/.locks.log`.

### A/B run dirs

A full A/B's run dirs are ~20 GB; copies of them have filled the disk.
- `ab-bytes.sh [--keep-runs] [--out DIR] <A> <B> <entry>…` keeps its results in DIR (default
  `out/ab-runs/<stamp>-<pid>/`): `report.txt` (its output), `summary.txt` (`same|DIFF|ERROR|cached|control
  <entry>`), `{a,b}.regress.txt` (each side's regress verdict lines; the report's `regress non-PASS` line names
  its FAIL/MISSING/ERROR entries), `<entry>.diff` and `{a,b}/<entry>/` (+ `.log`) for DIFF/ERROR entries only (a
  DIFF from cached sums has `b/` only; `--explain DIR` replays both, REGRESS.md), `binaries.txt` (A and B). A `same` entry's
  run dirs are deleted when it finishes; `--keep-runs` keeps every entry's (debugging). Don't copy run dirs
  out of `out/regress` yourself: `{a,b}/<entry>` are already outside its prune.
- `det-twice.sh [--keep-runs] <replay> <out-dir> …`: the same rule for `<out-dir>/{a,b}/`.
- `out-prune.sh [--apply] [--hours N]` lists A/B run dirs (`out/ab-runs/*`, `out/*/*runs`, `out/*/*/*runs`;
  never `out/regress`) with nothing inside modified for 24 h, no open fd or cwd under them and no live
  `.lease`; `--apply` deletes them. Prints `<GB> <age h> <dir>` and a total.

### Deleting under out/

Every delete is guarded and logged, so a lost shared dir names its deleter:
- Every tool deletes under out/ through `rm-out.sh [--target <path>]… <path>…` (or `. tools/rm-out.sh; rm_out …`).
  It refuses the shared out and anything above it, a direct child of it (`out/<x>`), an entry dir
  `out/regress/<e>`, unless that exact path is a `--target`, and a trailing slash on a symlink
  (`rm -rf link/` deletes the target's contents). A refusal exits 3; the other paths still go. Each delete
  appends `<UTC> <pid> <resolved path> <caller>` to `out/.deletes.log` (rotated at 8 MB to `.deletes.log.1`).
  Rust's twin for run dirs: `replay/src/regress/rmguard.rs`.
- `out-census.sh <out>` (run by every `locked.sh` call, at most every 5 min): `out/.census/now.txt` lists the
  top level with birth times; `changes.log` gets `<UTC> -|+ <name> <birth>` per change. No locked.sh call in
  5 min (idle box), no census: nothing changes then either, short of a manual delete.
- `out/.locks.log` has a `got` line per acquisition (`locked.sh` header), so a killed holder is named.
- `python3 -I tools/mem-admit.py status --out <main out>`: which heavy, vanilla and gate jobs hold memory, what they
  still reserve, the room left and who waits for it (docs/net/LOCKS.md § Memory admission).

## The wave (coordinator)

| Script | Use |
|---|---|
| `merge-batch.sh` | tracked source of the installed `out/coord/merge-batch.sh` |
| `wave-daemon.sh`, `wave-checks.sh` | back-to-back waves from main's queue, pre-wave checks, bisect (docs/net/replay/MERGING.md § Wave daemon) |
| `merge-wave.sh` | merge, gate, regress ratchet, byte ratchet, push, archive `out/bin/<master>/replay` + `replay-physx` (MERGING.md) |
| `fastgate.sh`, `fastgate-queue.sh` | v2: one push at a time to master, sample-replayed, wire-judged (docs/net/replay/FASTGATE.md) |
| `vecstatus-after.sh` | after each landing: vector status of the new master tip, newest tip wins (FASTGATE.md step 9) |
| `docs-only.sh <base>` | the docs-only fast path's allowlist |
| `wave-hashes.sh` | per-entry output digests, `out/wave-hashes/<master>/` |
| `mq-scratch.sh <dir>` | scratch clone + local origin for merge-batch dry runs (`MB_ROOT=`) |
| `wave-tools-test.sh <dir>` | script tests of the above |

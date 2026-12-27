# tools/

Each script's header holds its usage; subdirectories have their own README or doc (CLAUDE.md § Layout).

## From an edit to master

| Script | Use |
|---|---|
| `worktree-add.sh --slot <name> -b <branch>` | your reused worktree |
| `fn-check.sh [<fn>]` | the changed rsf-server fns against their vectors, in seconds (docs/net/FN-CHECK.md; whether it matches a full build: `fastloop/kinds.sh`) |
| `prepush.sh --quick` | cargo check and lints while iterating |
| `prove.sh [--entries …\|--reach\|--full] [--capture <dir>]… [--exact-base] [--remote buildbox] [--ship]` | committed fix → branch-only A/B against master's baseline (the newest ready one, its uncovered commits named; `--exact-base` waits for the merge base's) + ship's checks, `ready to ship: yes/no`; `--reach`: the entries that ran a changed fn; a ready `--full` proof lets the gate skip its full re-run (docs/net/replay/FASTGATE.md § Prove, § Reach, § Remote, § Proof accepted) |
| `prove-rejudge.sh` | a full proof that only missed `Regress-Accept` trailers, once they are committed: ready without a second replay (FASTGATE.md § Proof accepted) |
| `proof-accept.sh write\|check` | a full proof's manifest (prove.sh) and the gate's check of it (FASTGATE.md § Proof accepted) |
| `ship.sh [--vector]` | finished fix → pushed and queued |
| `fastgate-queue.sh`, `fastgate.sh` | one push at a time to master (docs/net/replay/FASTGATE.md) |
| `nightly.sh` | the full regress at 02:30 UTC, with bisect (docs/net/replay/NIGHTLY.md) |

## Looking into something

| Script | Use |
|---|---|
| `replay-at.sh <sha>` | a replay binary for a commit |
| `regress-bisect.sh <entry> <good> <bad>` | first bad commit for an entry |
| `ab-bytes.sh <A> <B> <entry>…` | whether two binaries send the same bytes (`--baseline <dir>` for A: only B runs) |
| `baseline.sh get\|status\|newest <sha>` | master's full regress + output hashes per landed commit, made after each landing from the gate's own run plus what it didn't replay (FASTGATE.md § Baseline) |
| `det-twice.sh <replay> <out-dir> <entry>…` | whether one binary does, run to run |
| `ab-needed.sh <base> <head>` | the entries a change reaches |
| `SPEC=<spec.json> truth-run.sh` | vanilla's live values of fields of every object of a type at boot (or N s after), no new C# (docs/truth/TRUTH-EXTRACTOR.md § Spec dump) |
| `stepdiff.sh` (`task stepdiff`) | a fn's first differing statement (docs/oracle/STEPDIFF.md) |
| `samply-top.py <profile.json>` | flat profile per fn of a samply recording |
| `mem-admit.py status --out <main out>` | who holds memory and who waits |
| `script-tests.sh <dir>` | tests of these scripts |

## A/B run dirs
Kept results live in `out/ab-runs/<stamp>/`. `out-prune.sh [--apply]` removes run dirs idle for 24 h.

## Deleting under out/
Delete only through `rm-out.sh [--target <path>]… <path>…`. It refuses shared data (`out/<x>`, `out/regress/<entry>`)
unless that exact path is a `--target`, and logs to `out/.deletes.log`.

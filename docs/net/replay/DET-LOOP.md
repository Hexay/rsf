# det-loop

Unattended divergence finding on the det scenarios (DET.md), one pass per landed master. Its output,
`out/det/queue.tsv`, is the fix agents' work list (FIX-AGENT-BRIEF.md § Loop).

```
tools/replay-at.sh <sha>                    # archive that master's replay + replay-physx once
task det-loop -- pass [name…] [--reruns 4] [--stepdiffs 1] [--dirty]   # background it: hours
task det-loop -- board [sha]                # print a board's totals
```

Run it from a clean checkout at the master sha. `--dirty` is for testing the tool only.

## A pass

1. **Board.** `replay regress run` every `data/regress/det-*.toml` with `out/bin/<sha>/replay`. Each
   scenario's report.json `det` gives one row of `out/det/board/<sha>.tsv`: scenario, frames, exact
   prefix, exact, boot takes matched and boot divergence id (`-` once boot matches; DET.md § Judge),
   and the first stream, frame and divergence.
2. **Diagnose** each non-exact scenario at its first divergent frame `at`:
   - A boot divergence (`at` -1): probes arm from the det start and can't see it. The row is `boot`,
     its `next` is `tools/det-phases.py <store> <ours run> --from <boot_div_id>`, and no re-run is queued.
   - No wide-probe recording of it yet: queue a vanilla re-run with every probe armed
     (`out/det/probe/<recording>/<scenario>/wide`). The re-run replays the scenario's `det-input.bin`
     up to `at + 8`.
   - Ours traced up to `at + 10` with the same probes, then calldiff (CALLDIFF.md). It picks the first
     divergent call, its `/// port:` site and the vanilla decomp line.
   - A divergent call with a `pre` record is `ready`; its stepdiff line goes in the row. Without one,
     queue a re-run with that fn armed as a vector probe (`…/vec/<fn>`). The same call is found there by
     (det frame, `this`, occurrence).
3. **Re-runs** (vanilla lock, `--reruns` per pass) run, and only the scenarios they fed are
   diagnosed again. Re-runs over budget are printed and wait for the next pass.
4. **stepdiff** runs on the earliest `ready` findings, one per fn, `--stepdiffs` per pass. The
   result is `stepped:same`, `stepped:differs` or `stepped:unproven`. `unproven` means ours skipped a
   `pre` field it can't set; it is never read as clean.
5. **Queue.** Findings are deduped by (fn, kind, site). They are ranked by scenarios blocked, then
   earliest frame, and written to `out/det/queue.tsv` with their `next` command and report.

The board's regress runs `--fresh`: the wave already cached these verdicts, and a cached verdict has
no run dir. Over 10 entries it takes the gate lock. A re-run needs `tools/det-record.sh`'s INPUT
mode; without it, the re-run is refused.

## Statuses

| status | next step |
|---|---|
| `ready` / `stepped:differs` | take it: run the row's stepdiff, fix, prove with the targeted A/B and det gate (BRIEF § Loop); stepdiff never blocks a push |
| `boot` | run the row's det-phases; fix the boot order; proof is boot_div_id moving on |
| `stepped:unproven` | make the skipped `pre` field settable on ours, then stepdiff again |
| `stepped:same` | this vector agrees: the cause is in the caller or the inputs; read the calldiff report |
| `needs-vector` / `needs-probes` | a vanilla re-run is queued for the next pass |
| `ours-only` | ours makes a call vanilla doesn't: read the site, there is no vanilla vector |
| `no-call` | no armed fn diverges: the cause is below the probes; arm deeper (PROBES.md) |

## Gate

A det entry is judged only on its exact prefix (DET.md § Judge): the merge gate fails it when the
prefix shrinks. Gaining frames ratchets the floor via `--update`.

## Files

| path | what |
|---|---|
| `out/det/board/<sha>.tsv` | one row per scenario at that master |
| `out/det/queue.tsv` | the ranked work list (latest pass) |
| `out/det/loop/<sha>/<scenario>/` | ours trace, calldiff report, `calldiff.first.json` |
| `out/det/loop/<sha>/stepdiff-<fn>.txt` | stepdiff output |
| `out/det/probe/<recording>/<scenario>/` | vanilla re-runs (`wide`, `vec/<fn>`), shared across shas |

# Nightly full regress

The fast gate (FASTGATE.md) replays only a diff-selected sample. Once a night `tools/nightly.sh` replays every entry
on origin/master's tip and finds what the samples missed (research/porting-workflow-v2.md § Lines → gate).

## Run
- Timer: `rsf-nightly.timer` (02:30, Persistent) → `rsf-nightly.service` → `tools/nightly.sh`. Unit sources are in
  tools/systemd/. Install: `cp tools/systemd/rsf-nightly.* ~/.config/systemd/user/ && systemctl --user daemon-reload
  && systemctl --user enable --now rsf-nightly.timer` (main).
- It runs a copy of itself (waves reset the main checkout), in the detached worktree `../rf-nightly` (`NIGHTLY_WT`) at the tip, with
  the archived master binary (`tools/replay-at.sh`, which builds on buildbox only when none is archived). It takes
  `out/nightly/.lock`, and its replays go through the gate lock like any full hold.
- `regress run` over every entry without `--update`, with one quiet rerun of timeouts. Verdicts come from
  `tools/wire-judge.py verdicts`.
- `tools/clippy-features.sh`: clippy over rsf-server's `physx,steam`, buildbox first. No push or gate runs it since
  2026-12-13 (it took 361 of binds-invokers-2's 1,400 s). A failure is a `NIGHTLY CLIPPY …` line every night until it
  is fixed, and the last line of every report says ok or FAIL. It waits in the idle class for at most an hour
  (NIGHTLY_CLIPPY_IDLE_S), then queues as a plain build. A night that ends before it does writes
  `NIGHTLY CLIPPY … not run`.

## Each failure that wasn't failing last night (open quarantines skipped)
| class | action |
|---|---|
| internal | tracked item + `--accept` |
| wire / error | `tools/regress-bisect.sh <entry> <last nightly tip> <tip>` (buildbox-only builds) |
| … FIRST BAD found | `NIGHTLY REVERT? <entry>: … <sha> <subject>`: a revert proposal for main (`git revert -m 1` of that merge) |
| … `<good> already fails` | it fails on every master the bisect could judge: quarantine (tracked item) |
| … neither | `NIGHTLY UNBISECTED` with the bisect's last line |

A wire failure in an entry that a fast-gate merge since the last nightly capped out of its sample
(`out/fastgate/capped.log`, FASTGATE.md § Sample cap) names those merges in its line (`the fast gate skipped it in
<branch>@<sha>`).
Only the first `NIGHTLY_BISECT_MAX` (5) wire failures bisect: one regression often fails many entries.
The tracked items and accepted ceilings go out as branch `nightly-<stamp>` through `tools/ship.sh`. While the fast
gate is enabled they are queued for it. Otherwise main queues them.

## Output
`out/nightly/<stamp>/`: regress*.txt, verdicts.tsv, bisect-<entry>.txt, tip, report.txt. One `NIGHTLY …` line per
finding goes to `out/fastgate/events.log` (main's feed). `--dry` writes no accept, branch or ship.

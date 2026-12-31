# Nightly full regress

The fast gate (FASTGATE.md) replays a diff-selected sample. `tools/nightly.sh` replays every entry on origin/master's
tip at 02:30 UTC and finds what the samples missed.

## Run
- Timer: `rsf-nightly.timer` (Persistent) → `rsf-nightly.service` → `tools/nightly.sh [--dry] [<sha>]`. Install (main):
  `cp tools/systemd/rsf-nightly.* ~/.config/systemd/user/ && systemctl --user daemon-reload && systemctl --user enable
  --now rsf-nightly.timer`.
- It runs a copy of itself in the detached worktree `../rf-nightly` (`NIGHTLY_WT`) at the tip, with the archived master
  binary (`tools/replay-at.sh`; a build, if any, in a free local slot, else on buildbox). It takes `out/nightly/.lock`; its replays go through
  the gate lock.
- `regress run --fresh` over every entry (no outcome cache) without `--update`, with one quiet rerun of timeouts. Verdicts:
  `tools/wire-judge.py verdicts` (WIRE-JUDGE.md § Classes).
- The union of every run's port-fn coverage → `coverage.json`, with the tip in `head` (read by `tools/ab-needed.sh` and
  `porttags progress`).
- `tools/clippy-features.sh`: clippy over rsf-server's `physx,steam`, which no push runs. A failure is a
  `NIGHTLY CLIPPY …` line every night until fixed. It waits in the idle class for at most `NIGHTLY_CLIPPY_IDLE_S`
  (3600) s, then queues as a plain build.
- The tip's baseline (`tools/baseline.sh harvest`) and every entry's report and sums in `out/ab-runs/<stamp>-nightly/`, laid
  out as a full proof's run; `out/prove/nightly/<stamp>/ab.txt` names it for the RPC count.
- `tools/newly-wrong.py` against the last night's run: actions that were right then. Totals hide one behind a fix, so this
  is the only check for it: `NIGHTLY NEWLY-WRONG …`, list in newly-wrong.txt.
- The ratchet of every entry that passed (from this run's cached outcomes): a push ratchets only its sample.

## Suites
`tools/nightly-suites.sh`, last and idle class: clippy and the server suite without physx, botfarm's build, then `tools/vecstatus-after.sh`
(vectors, emitted bodies; its `out/vectors-baseline/<tip>.json` is what the next day's pushes compare with). A failure is
`NIGHTLY SUITES …`.

`tools/data-tests.sh <log dir> [<filter>]` is one of them: the server tests with physx and the ones that need the game's data
(`#[ignore]`), which no push runs. It fails only on a test the last night's data-tests-failing.txt lacks.

## Fields
The replay compares an entity message by kind and count, so a leaked or missing field fails nothing. `replay fields mine
--out fields.tsv --since <the last night's>` reads the runs' files and lists each field path that only one side ever
fills, per side, viewer (`own` = the viewer's own player) and prefab. It gates nothing; report.txt gets the count and the
rows the last fields.tsv lacks (at most `NIGHTLY_FIELDS_MAX`, 20; all in fields.txt).
- `only ours` = a leak until shown otherwise; `vanilla` = the client misses it.
- `late`: entities where the other side sent the viewer too few messages to reach the first filled one. A row that is all
  `late` is about the number of sends, not the field.
- Not seen: entities only one side sent, unpaired ids, and a field both fill with different values. For the last,
  `replay fields --values <run dir>` compares the n-th message with the n-th per entity and viewer; a `(sends)` row
  means another number of them, so its entity's later pairs may be shifted. Clock-derived fields (`time`, cooldowns,
  temperatures) are rows like any other; `by_id` counts values equal only once vanilla's ids are read as ours'.

## Each failure that wasn't failing last night (open quarantines skipped)
| class | action |
|---|---|
| internal | tracked item + `--accept` |
| wire / error | `tools/regress-bisect.sh <entry> <last nightly tip> <tip>` |
| … FIRST BAD found | `NIGHTLY REVERT? <entry>: … <sha> <subject>`: a revert proposal for main (`git revert -m 1` of that merge) |
| … `<good> already fails` | quarantine (tracked item) |
| … neither | `NIGHTLY UNBISECTED` with the bisect's last line |

A failure in an entry that a fast-gate merge since the last nightly capped out of its sample names those merges
(`the fast gate skipped it in <branch>@<sha>`; FASTGATE.md § Sample cap). Only the first `NIGHTLY_BISECT_MAX` (5) wire
failures bisect: one regression often fails many entries. The tracked items, accepted ceilings and ratchet go out as branch
`nightly-<stamp>` through `tools/ship.sh`.

## Output
`out/nightly/<stamp>/`: regress*.txt, verdicts.tsv, payload.tsv, fields.tsv, fields.txt, coverage.json, head, bisect-<entry>.txt, tip,
report.txt. One `NIGHTLY …` line per finding goes to `out/fastgate/events.log`. `--dry` writes no accept, branch or ship.

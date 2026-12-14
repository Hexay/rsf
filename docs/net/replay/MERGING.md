# replay — landing, bisecting, installing
A branch lands through `tools/ship.sh`, which pushes it and queues it for the fast gate: FASTGATE.md. One push at a
time, nothing else writes master. The nightly replays every entry: NIGHTLY.md.

Bar: no entry's wire-visible output gets worse and no det exact prefix shrinks (WIRE-JUDGE.md).

## Trailers
One line each in a commit message of the branch, checked by `tools/prepush.sh` and again by the gate.

| trailer | effect |
|---|---|
| `Regress-Accept: <entry>: <reason>` | the gate runs `--accept` on that entry when it fails; only for a reviewed trade |
| `Regress-Retire: <entry>: replaced by <twin>` | required form when an entry's toml is replaced by a twin: the branch deletes the first, the twin exists |
| `Vector-Skip: <Type.Method>: <why>` | a new port tag without vectors (REGRESS.md § Selective gate) |
| `Pin-Add: <Type.Method>: <why it can't be seeded>` | a newly pinned method (REGRESS.md § Pins ratchet) |
| `Trailer-Fix: <sha>: <why>` | withdraws a malformed trailer of that commit |

A later well-formed line with the same key and name also supersedes a malformed one.

## Merging
`.gitattributes` sends `data/regress/*.toml` through `tools/merge-regress.py`. Once per clone (worktrees share it):
`git config merge.regress.driver 'python3 -I tools/merge-regress.py %O %A %B'`. It keeps ours' values, adds keys only
theirs has, takes the lower `max_*` (a raise with a new `accepted` reason stays) and the union of `accepted` and
`absent`. The result may be tighter than the merged code meets: the gate then fails that entry.

`crates/rsf-server/src/emit/generated/` is regenerated after a merge, never merged by hand (FASTGATE.md § Steps).

## Docs-only pushes
A diff that passes `tools/docs-only.sh <base>` (only `*.md`, `docs/`, `research/`, none of them pulled in by
`include_str!`/`include_bytes!`) skips build, tests and replay. A comment edit in a crate is not docs-only.

## Bisect
```
tools/regress-bisect.sh <entry> <good-sha> <bad-sha>
```
Finds the first bad first-parent commit for one entry. Commits that leave the binary's inputs alone share a step;
steps run on the archived binaries `out/bin/<sha>/replay` (the gate archives each landing; `tools/bin-prune.sh` keeps
the last 100), and it builds only when none is left in the range. Every binary is judged by this checkout's
`data/regress/<entry>.toml`; an ERROR (an old binary on a newer bake or toml) skips the step. Output:
`FIRST BAD <sha> <subject>` and the entry's `report.txt` diff, last good vs first bad (`DIFF_LINES`, 80).

## Installs
Truth files and regress stores live in the shared `out/`, outside git. Main installs them, with the gate stopped; never
copy into `out/truth` or a pinned `out/regress/<entry>` by hand, and never from a branch. Run everything from a checkout
at origin/master.

1. `tools/fastgate-queue.sh stop`, then wait for `STOPPED` in `out/fastgate/events.log`.
2. Apply: § Truth installs or § Regress installs.
3. Full regress on master's archived binary:
   `bin=$(tools/replay-at.sh origin/master) && tools/locked.sh gate "$bin" regress run -j 7`
4. A failure master didn't have before: revert.
5. `tools/fastgate-queue.sh start`.

### Truth installs
`tools/truth-install.sh` copies staged files into `out/truth/26139947/` (`TRUTH_DIR`). Write the manifest by hand, one
`<branch>\t<new|changed>\t<staged file>` line per file: `new` never overwrites, `changed` keeps `<f>.bak-<stamp>`.
```
tools/locked.sh gate tools/truth-install.sh apply <manifest> [branch…]
tools/locked.sh gate tools/truth-install.sh revert <manifest> [branch…]     # from <manifest>.applied
```
To see a staged dump's effect first: `RSF_REGRESS_TRUTH=<full staged dump> regress run <entry>…`.

### Regress installs
A re-pin changes an entry's store and its toml together, so the store is staged off the shared one: run `regress pin`
or `pin-det` with a staging root as cwd, whose `out/` links every shared child but a real `out/regress`, and
`RSF_REGRESS_SET=<branch checkout>/data/regress`. `tools/det-repin.sh <list>` does this for every det entry
(list format in its header; `--dry` first): stage `out/det/repin-<date>`, branch `fix-repin-<date>`, shipped. Its
`install:` line names the entries, and any physics file that must be copied into `out/physics/<build>/` first: no script
does or reverts that copy.

Stop the gate before the branch is shipped: queued ahead of its stores, it fails.
```
REPLAY=$(tools/replay-at.sh origin/master) tools/locked.sh gate tools/regress-install.sh apply <stage root> <entry>…
tools/fastgate.sh <branch>                                                   # lands the tomls; replays every changed one
tools/fastgate-queue.sh rm <branch>                                          # if ship.sh had queued it
tools/locked.sh gate tools/regress-install.sh revert <stage root>            # if it didn't land
```
`apply` refuses, before touching anything, unless each current store matches master's toml; the old stores go to
`out/regress-backup/`. Until the tomls land, other checkouts' runs of those entries say `MISSING`. Run step 3 after the
branch has landed.

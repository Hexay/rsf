# The vector board

One command for "what blocks the most fns right now": every vector of every set through every harness,
each fn's state, and the non-passing fns grouped by cause.

```sh
python3 -I tools/board.py run                         # background it: builds this tree's test binaries if it has none
python3 -I tools/board.py run --emit                  # the emitted bodies too (slow builds)
python3 -I tools/board.py run --only RUN:G3           # only the vectors of one group of an earlier run, on this tree
python3 -I tools/board.py run --set cap=<dir>         # a private set beside tools/board-sets.tsv's
python3 -I tools/board.py show RUN --fn Door.SetLock  # one fn's non-passing vectors, both sides
python3 -I tools/board.py compare OLD NEW             # what moved, under the commit that can have moved it
```

Code: `tools/board.py` (builds, runs, restarts), `rsf_vectors::board` (a harness's leg), `tools/porttags/src/board/`
(report), `rsf_vectors::reason` (can't-run texts). Runs are in `out/board/<name>/`: `<leg>.jsonl` records,
`board.json` (per fn), `groups.json`, `groups/<id>.only`. Binaries are kept per tree in `out/board/bins/`, so
`--bins ID` reruns an older tree without a build.

## States

Per called census method, the worst of its vectors on the body that runs (the hand port if any harness can call
it, else the emitted body). Per vector: fail, differs on an incomplete bench, unknown, pass, skip, the first that any harness reports.

| State | Meaning |
|---|---|
| no input | ported, no vector in any set |
| unknown | a vector killed or hung its harness, or has no answer while a harness is missing or cut short |
| can't run | every vector skips, or no harness has a body |
| fails | any vector fails on a bench holding all the recorded state |
| differs, bench incomplete | none does, but one differs where the bench lacks a recorded field (`FailUnmodelled`): ours or the bench, the board can't tell. Grouped by the first such field |
| passes, part can't run | passes and skips |
| weak: proves nothing | no pass shows anything vanilla changed (docs/oracle/BATCH.md § Proof) |
| weak: effects unchecked | the same, and vanilla's record shows effects the harness can't see |
| weak: one outcome | a bool or enum fn that only returned one of the values its IL can (`evidence::returns`) |
| verified | all pass, something proves it |

`porttags progress` applies the same rules to `data/vectors`. The vectors are counted from the files, never from the
logs: a leg is complete only when its last line is `end` and its record and per-file counts match. Exit 3 = a
leg is incomplete; `compare` exits 1 when a fn got worse.

A vector whose record is in doubt has a row in `data/vectors/untrusted.tsv`: it neither proves nor fails its fn, here and
in `porttags progress`. Drop the row when it is re-recorded.

## Groups

`fns` = called fns the cause touches, `only` = those with no other cause (what fixing it alone can free),
`census calls` = their calls. `tools/porttags/src/board/cause.rs` maps texts to causes; one it doesn't know
shows as `unclassified`.

## Reasons

A vector that can't run says `<kind>: <key>[ | <detail>]`, built with `rsf_vectors::reason` (the kinds are there).
The key names the one thing to add and holds nothing that varies per vector; ids and values go in the detail.
The first blocker is the reason, the others are `also …` in the detail. A type of ours carries its crate.

Known limit: rsf-io's `unrecorded: Powergrid.enabled` sees vanilla's reads in the fn and its recorded direct calls; one deeper in an unprobed callee is missed.

## A new harness

One line in its vector test before its own checks, `if rsf_vectors::board::leg(Ok(&port)) { return; }`, and a row
in `tools/board.py` `LEGS`. A new set is a row in `tools/board-sets.tsv`.

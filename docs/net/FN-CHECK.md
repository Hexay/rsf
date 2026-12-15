# fn-check: one changed fn, checked in seconds

`tools/fn-check.sh [<fn or vector substring>[,…]]` compiles only the rsf-server fns this checkout changed, puts
them in front of a prebuilt rsf-server and runs the vectors. About 5 s with a filter, 20-35 s for every vector,
under 1.5 GB, no heavy slot. **For iterating only: what counts is the normal build** (`tools/vector-check.sh`,
`tools/ship.sh --vector`), which still runs before anything lands.

- `--vectors <dir or .jsonl>` (repeatable): a capture's or a generated set under `out/` instead of `data/vectors/server`.
- `--emit`: the emitted bodies in place of the hand ports. Without it an edit under `emit/` is judged only where
  no hand port answers the tag.
- `--tree <checkout>`: for a slot whose base has no `tools/fn-check.sh` yet; call main's copy with it.

## Reading the result

Counts per fn, with the artifact's own in brackets where they moved. `LOST` = the artifact passed that vector and
yours doesn't; `still fail` = neither passes. "observations differ" also counts vectors whose outcome stayed the
same but whose raw result moved. With no filter only the fns that moved are listed.

| exit | means |
|---|---|
| 0 / 1 | ran: nothing lost / a vector lost its pass |
| 2 | usage, or no vector matches the filter |
| 3 | refused, nothing ran: the named edits need the normal build. Edits that landed on master after the nearest artifact, or no artifact at all among HEAD's ancestors, are not refused: fn-check builds the artifact of HEAD's fork from origin/master (up to 6 min, `tools/fn-artifact.sh`) and runs on it |
| 4 | no artifact fits even after building the fork's (above): merge origin/master, or use the normal build |
| 5 | the changed fns don't compile: your error, or an overlay limit (the normal build tells) |
| 6 | the run crashed |
| 79 | no memory slot: not run |

## What it can check

Fn and method bodies (hand, emitted, binding), new fns, types and impls, changed consts, registrations
(`inventory::submit!` and the macros over it), port fns that came or went. Refused: a changed struct, enum, trait or
`macro_rules!`, generic methods, `physx` code (the vector build has that feature off too), and any other crate's
source; and what changes code you didn't touch (`overlay/gaps.rs`): a fn's signature, a renamed or `mut` parameter
included, the attributes of a fn, impl or mod, a `const fn`, what `#[hit]` expands to, a swapped trait or glob import.
A refusal for code that landed since the artifact says so. `python3 tools/fastloop/stats.py`: how often it
refuses, by reason. Data edits outside `data/vectors/` aren't seen: the bench reads the artifact's `data/`.
A filter also drops the other vectors' callee records, so before you trust a filtered pass, run it once without.

## How

`tools/fn-artifact.sh <sha>` copies that sha's rsf-server source, makes every item `pub` and every fn
`#[inline(never)]` (`fastloop publicize`), and builds it once. `fastloop overlay` writes a crate with the changed items in a mirror of their
modules; its `main` (`runner.rs`) writes a jump at each old fn's entry to the new one, so every caller in the prebuilt
library reaches the new body. A changed const, generic or inline fn also recompiles its users, up to 80. A module with a
changed registration registers again in full, and `unlink.rs` takes the base's entries out of the lists.

Artifacts: `out/fn-check/art/<sha>/`, read-only, about 2 GB apparent each, the newest 6 kept. After each landing
`tools/fn-artifact-after.sh` builds the newest tip's in a push's lock class, unless neither anything it compiles nor
`tools/fastloop` changed. By hand: `tools/fn-artifact.sh <sha>` (background it). A checkout uses
the nearest ancestor of its HEAD. Work dirs: `out/fn-check/work/<checkout>/`, about 0.3 GB, dropped after 2 days unused.

## Trust

`tools/fastloop/compare.sh` compares every vector's raw observation byte for byte: `landed <sha>` (the landing as an
overlay on the previous artifact, against its own artifact), `fns <sha> <file>…` (every fn of a file recompiled
unchanged) and `normal <sha>` (the artifact against vecstatus's normal build, per-fn counts).
`tools/fastloop/kinds.sh <sha>` tests whether it recognises edits: one real edit per kind (`kinds.toml`), refused or
seen by a vector, then all the accepted ones together against one normal build. Run it when `tools/fastloop` changes;
a new kind of edit, or a wrong pass, gets an entry. Results of both:
`out/fn-check/compare.tsv`. A difference leaves `out/fn-check/DIFFERS.*`, which every fn-check run prints: don't
trust results until it is explained and the file removed.
`BasePlayer.EndActiveConversation` is left out: two runs of one binary differ there.

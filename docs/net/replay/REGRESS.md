# replay — regression set
Reference for docs/net/REPLAY.md (read its § Which tool first).

## Regression set (`task regress`, `regress/`)

```
task regress:pin -- <run-dir> <name> [--map F] [--colliders F] [--note T] [--from-mark L --to-mark L]
task regress -- [name…] [--update | --accept REASON] [-j N] [--keep N]   # = replay regress run; -j 4 default (outside locked.sh gate: one filtered slot, -j 1)
```
Captured windows (a botfarm scenario dir or `repro` `r<n>`) that must not get worse.
`pin` copies tap.jsonl, window.sav, rand.jsonl, probe.jsonl and the world's `.map` (default
`<run-dir>/../vanilla*/*.map`) into `out/regress/<name>/` (reflinks on btrfs), replays it once
and writes `data/regress/<name>.toml`: the replay flags botfarm used (marks `start-<n>`/`end-<n>`,
the members as moderators), a blake3 per file, and `[expect]` = today's numbers. `run` replays
every entry in parallel (output `out/regress/<name>/last-<worktree>-<pid>/`, log `.log` beside it, per checkout and process since `out/` is shared; the verdict line
ends with it; "the newest run" is always your checkout's: `out/regress/<name>/mine` in firstdiv/statediff/randdiff/joins paths, `firstdiv|statediff out/regress/<name>`,
`replay regress mine <name>`, none of yours = an error; older `last-<pid>` dirs work passed explicitly; each run ends by pruning every
entry to its newest 3 runs plus those of live pids and leased runs: `--keep N`, `RSF_REGRESS_KEEP`, or
`regress prune [--keep N]` alone; a script that reads or copies run dirs after its run exits sets
`RSF_REGRESS_LEASE=$$`, so each dir gets a `.lease` that holds while that pid lives, ≤ 24 h, as
ab-bytes.sh, det-twice.sh and regress-keep.sh do: `regress/lease.rs`) and prints one line
each: `PASS`, `FAIL` (a ceiling exceeded, or an `absent` cause back), `MISSING` (a pinned file
gone or changed: re-pin, never skipped), `ERROR`; exit 0 only when all pass. Ratchet: `max_differ`,
`max_unmapped`, `max_kicked`, `max_unequal_probes` only go down (`--update` lowers them to the
current numbers); `causes` is the list at the last pin/update, and a cause gone by the next
`--update` (or gone between the capture's own replay and the pin) joins `absent`, matched as a
substring of `<kind> @ <target>: <reason>`. Loosening is `--accept "<reason>" <name…>` (names
required): ceilings reset to the current numbers, causes back leave `absent`, and the reason plus
what it let through is appended to `[expect] accepted` (re-saves drop TOML comments). Use it only
for a reviewed trade, e.g. a fix that pairs more actions and so exposes other areas' causes.
`kicked` counts only ours' kicks vanilla's window did not have: each kicked connection pairs with
an unused in-window kick in the window's `vanilla.log` of the same user and reason (`regress/kicks.rs`);
paired ones show as `(+N as vanilla)`. The log is pinned with new entries, copied into older
entries' stores from `source` on their next run; without one every kick counts.
The first entries were the siege repros (mortar, ballista, console-spawned guns) and siege-wire s1–s4; ~1 GB per replay.
An entry with a pinned `window.end.sav` replays with
`--save-end` (STATEDIFF.md § World-state diff). `live_animals = true` under `[replay]` (trial on all:
`RSF_REGRESS_LIVE_ANIMALS=1`) runs ours' animal AI instead of their pins (docs/server/AI.md § Server).
Only captures whose `rand.jsonl` has `gen2_state` records (tap since fix-ai5) should carry it:
elsewhere ours' brains start fresh and an AI fix can only move them away from vanilla's unrecorded
animals. `run` marks such an entry `WARN` and refuses `--accept` on it (`entry::check_live`); drop
the flag instead; `regress pin … --live` sets it and refuses such a capture. No entry runs live
without the records since fix-ai9.
`RSF_REGRESS_SERVER='+rsf.trace F'` adds server args to every entry's replay (a trace on a
filtered run; part of the cache key like every `RSF_*` var). An entry's own `server = ["+rsf.wolf.live 1"]`
under `[replay]` goes after it (ai9-wolves gates its wolves this way).
`RSF_REGRESS_TRUTH=<dir>` replays every entry on a staged truth dump (a truth run's impact before
it replaces out/truth).

### Outcome cache (`regress/cache.rs`)

A `--fast` window replay is deterministic, so `run` stores each entry's numbers in
`out/regress/<name>/cache/<key>.json` (newest 6 kept) and reuses them: the key hashes the replay
binary's bytes, the entry's `[replay]` section and pinned checksums, the bakes it reads
(`out/{truth,physics,building,combat,climate,occlusion,ledger}`, by path + size + mtime), every
`data/` file outside `data/regress/` and data/replay-sendcount-known.toml, `STATEDIFF_EXAMPLES` and every `RSF_*` env var set
(trial switches such as `RSF_LIVE_CRITTERS` included; not `RSF_REGRESS_KEEP`/`RSF_COVERAGE`/`RSF_REGRESS_LEASE`). Ceilings are judged fresh on every run (`--update`, `--accept` included),
pinned files are still verified, and a reused line ends `[…s cached]` with no `last-<pid>/` output.
`--fresh` replays anyway (the output dir for a FAIL you want to read). `--cached-only` replays
nothing: exit 3 when any entry misses, else the normal verdict; `tools/fixgate.sh` tries it before
taking the gate lock, so a re-gate on an unchanged binary (an accept, a pin, a docs commit) needs
no gate lock and replays only new entries.
The key trusts the binary, not the commit: a binary built from the wrong tree (a shared build
worktree moved mid-build) hits that tree's outcomes under any label. Builders that cache binaries
per commit (`replay-at.sh`, `wave-attrib.sh`) hold a lock over checkout + build + copy.

### Send counts (`sendcounts.rs`, `regress/sendcount.rs`)

Each replayed entry also counts, for every entity idmap.json pairs, each S2C message type's
deliveries over the window: vanilla's tap.jsonl from `window.start` to `end`, ours' ours.jsonl over the same length
from `ours_origin`, paired connections only, RPCs per name. A row is one side sending ≥3× the other and ≥50
(the gate counts nothing else: a lamb flapping its state sent 4047 EntityPosition against vanilla's 104 while
regress said PASS). Rows group by prefab + message + the side sending more; data/replay-sendcount-known.toml
holds today's groups with their worst ratio, owner and reason. An entry FAILs (`WORSE: sendcount new|worse …`)
on a group outside it or a ratio > 1.5× the group's `worst`. A full run (no names, no `--quick`) with no
ERROR/MISSING prints the known groups no entry trips any more: delete them, like a vector baseline drop.
Every run writes idmap.json (without end saves, the live pairs alone); ids loaded from window.sav that it omits
pair to themselves, and a vanilla id sharing its ours id with another is dropped (the identity pair, else the lowest vanilla id, keeps it).
A run missing idmap.json or a capture is not counted; its line ends ` — sendcounts skipped: <why>`.
`replay sendcounts <run dir>… [--ratio R] [--min N]` prints one run's rows.

### Quick tier (`regress run --quick <area>`)

Runs the entries of one area plus every `rng_canary = true` entry (the ones a shared-RNG draw
shift moved before). An entry's area is its `area` field, else
its name up to the first `-` without trailing digits (`combat2-eats-s18` → `combat`); the
ballista/mortar repros say `area = "siege"`; `regress pin … --area A` sets it. The inner loop of
a fix agent; the full set still runs before push and once per wave.

### Selective gate (`tools/porttags`, `#[hit]`)

Every non-const `/// port:` fn of rsf-server carries `#[crate::probe::hit]` (or `#[port]`, which
sets the same bit): a static flag set on its first call, listed at exit by
`rsf_server::probe::write_hits` when `RSF_COVERAGE=<file>` is set. `regress run` sets it per
replay and keeps the newest plain (non-canary) replay's list as `out/regress/<name>/coverage.json`.
`porttags lint` (a fixgate stage) fails on a port fn without the attribute; `lint --fix` adds it.
It also fails a `/// port:` line naming several methods (SERVER.md § Port ledger convention) and any
`cfg(test)` under `crates/rsf-server/src` (SERVER.md § Tests).

`porttags select [--base origin/master] [--head REV] [-v]` maps the diff merge-base..head (the
working tree plus untracked files without `--head`) to entries:
- a changed line inside a port fn → that tag (a nested helper counts as its fn);
- inside another fn, or a struct/enum/field/const → the port fns a name-level call graph of
  rsf-server reaches (`porttags/src/graph.rs`): fns naming it, climbing through non-port ones up
  to 4 levels, plus the port fns each non-port fn on the way calls directly (a system with no
  port caller runs whenever its port callees do). `module::name` paths resolve exactly; a bare
  name only when few fns define/name it, else within its file. Reaching nothing → ALL;
- another item-level line → the file's tags (none → ALL); `use`/`mod x;` lines, blank and
  comment lines, `#[cfg(test)]` items and `tests.rs`/`*_tests.rs`/`tests/` files → nothing;
- `crates/rsf-io/src/device/` (`porttags/src/io.rs`): rsf-io's `traced` names are coverage tags
  too (`rsf_io::cover`, on under `RSF_COVERAGE`; `coverage.json` `io_instrumented`). A line in a
  fn → its `traced` literals; one in a fn without any, or outside fns → every device file's;
  `mod.rs`/`virt.rs` (kind map, dispatch) → ALL. An entry whose coverage predates the io tags is
  picked ("no rsf-io coverage");
- other crates' `src/main.rs`, `src/bin/`, `examples/`, `benches/` (not linked into the replay) and
  `select::UNREACHED` (linked, never run by a replay: rsf-client's bot driver) → nothing;
- **ALL** for any other workspace crate the replay binary links (`cargo metadata`: tools/replay,
  capdiff, rsf-net, rsf-physics, rsf-antihack, rsf-port, …), `data/` outside `data/regress/`,
  `Cargo.lock`, `Cargo.toml`, `rust-toolchain.toml`;
- selected: entries whose coverage holds a changed tag, plus every `rng_canary` entry, every
  entry whose toml changed and every entry without coverage yet. Prints `ALL` or the names.

`tools/fixgate.sh` runs only those (its `select` line names the count); `FULL=1` runs all, and only
a full green gate is stamped. `tools/merge-verify.sh` (`FULL=1`) and `tools/merge-wave.sh` always
run the full set on master, which catches what the name graph misses (trait dispatch, closures
stored and called elsewhere, a bare common name used outside its file).

**VECTORS** (port harness, research/port-harness-design.md § 6.1): fixgate's test stage sets
`RSF_VECTORS_STATUS`, so `crates/rsf-server/tests/vectors.rs` writes per-fn pass/fail/skip
counts to `out/gate/<run>/vectors.json`, and `select --vectors <it>` prints `VECTORS` when the
diff maps to tags only (no entry toml changed, not ALL) and each passes ≥ 2 vectors
(`porttags/src/vectors.rs` `MIN_PASS`) with no fail (a known.txt fail counts) or skip. Fixgate
then skips regress. A change outside port fns, to a fn without vectors or with a failing one
selects as above. `FULL=1` (merges) ignores it.
**Baseline**: each PASS wave stores its `vectors.json` as `out/vectors-baseline/<head>.json`; fixgate passes the merge
base's (nearest first-parent one) as `RSF_VECTORS_BASELINE`, and the test fails a fn that passes fewer vectors than
there while still having them: pass → fail-unmodelled/skip/fail counts, unless known.txt lists the vector.

**Vector-Skip** (research/port-harness-design.md § 6.2): `porttags lint` also fails a port tag new since merge-base(`--base`,
HEAD) that `out/census/*.json` shows vanilla calling and that has no
`data/vectors/server/**/<T.M>.jsonl`. Capture vectors (PROBES.md § Vectors), or put
`Vector-Skip: <T.M>: <why>` (reason required) in a commit message since the merge-base. Without a
census the check is skipped with a note.

**Perf-only changes**: the bar is byte-identical run dirs, not regress PASS. An order change inside a
frame (sends, draws) passed 184/184 once and only a byte compare caught it (fix-simbrain1). Copy the
base and the branch replay binaries out of `target/`, then
`tools/ab-bytes.sh <base-replay> <branch-replay> <entry>…` on the entries the change touches plus
one other. It prints `same|DIFF` per `.jsonl`/`.sav`/`.json` output and `statediff --ab`, and exits
1 on any DIFF. It keeps report, summary and DIFF/ERROR entries' run dirs only (tools/README.md § A/B run dirs). An entry a side ERRORs on prints why from its per-entry log (`timeout`, `panic: <site>
<message>`, else the log's last line); a missing binary exits 2. A moved call site can change a `site` line number in `det-spawns.jsonl`: check
that diff by hand. Master binaries: `out/bin/<sha>/replay`. A DIFF counts only if the base
binary run against itself is identical, so ab-bytes controls its own DIFFs: after the compare it replays A again
on the DIFF entries only (a `same` entry needs no excusal) and prints `== <entry> control: A against itself same:
the DIFF counts`, or `… differs too …` with the differing files; that entry's summary verdict becomes `flaky`
(exit 1 still; the rerun is kept in `c/<entry>`). Over 20% of entries DIFF or ERROR prints a WARNING (with or
without the control): that is more often a broken environment than the change (out/ pins re-made under an older
data/, binaries from another tree), so check A with det-twice first. `AB_CONTROL=0` skips the control; a whole-run
determinism check is `ab-bytes.sh <base> <base> <entry>…` or det-twice.
Output-digest cache: every side ab-bytes replays stores its outputs' sha256 in `out/ab-cache/<entry>/<key>.sums`
(`<key>` = `replay regress key <entry>`, the outcome cache's key; newest 12 kept). An entry whose A key
has sums and whose fresh B outputs all hash the same prints `== <entry> cached:<key>` and `same` lines
with no A replay and no statediff; any mismatch, missing sums or a binary without `regress key` replays A
and compares as above, so a verdict never rests on a hash mismatch. Hits are chosen before B stores,
so `<base> <base>` compares this run with an earlier one; once that control is all same, a later one with
the same key prints `== <entry> control:<key>` and replays neither side (`<key>.ctl`). The cache stays
small (sums ~1 KB, newest 12 per entry). `AB_CACHE=0` turns it off.

### Determinism (`tools/det-twice.sh`)

`tools/det-twice.sh <replay> <out-dir> [-j N] [entry…]` (no entries = all) runs one binary's
`regress run --fresh` twice under one gate hold, moves both sides' run dirs to `<out-dir>/{a,b}/`
and compares every file (run-dir names normalized), printing `DIFF <entry> <file>`; ~8 min for all
entries at `-j 5`. Every entry must be 0 differing: run it after any change to iteration order
(HashMap/HashSet walks, bevy queries, sorts with ties). A diff is intermittent: one clean sweep
proves little for a suspected cause, repeat the entry. Fixed on fix-detai (2026-11-21):
ai5-roam/ai9-bears/ai10-critters differed in aitrace/ours/randlog because `animal::shadow::init`
walked the `gen2_state` HashMap and stably sorted by time only; the moves' order reshuffled the
brains' table, so their tick order (and, with pinned draws, ai10-critters' values) varied.
The script takes the gate once for the whole compare, at merge priority (`LOCK_PRIO=1`) for up to
`AB_PRIO_MAX` (12) entries: a compare holds it a few minutes and gates a merge. Per-run holds yielded
to every merge and left perf branches waiting hours (`out/.locks.log`). Merge `origin/master` before the first compare and compare against
`out/bin/<merged base>/replay`; a merge after a clean compare means compiling and comparing again.

### Port progress (`porttags progress`, `task port:progress`)

The porting metric: how many of the methods vanilla calls (`out/census/<build>.json`) carry a
`/// port:` tag on master, per `--step` hours (default 24) since `--since` (default 14 days), also
weighted by call count, with the newly tagged count per step. `--merges` adds each first-parent
merge's new tags and how many of them vanilla calls, then the share of merges that tagged none.
Covered = tagged; verified = covered with a `data/vectors/**/<T.M>.jsonl` at that rev, plus (last
row only, `*`) a hit in one regress run's coverage: `--coverage FILE|DIR|last-<wt>-<pid>`, by default
the newest `out/merge-wave/<stamp>/coverage.json` whose `head` is `--rev` (else every
`out/regress/*/coverage.json`, which concurrent runs rewrite, with a warning; the run used is printed); both also
call-weighted. `TODO(exact)` = such lines under `crates`/`tools` at the rev (Breadth pass,
FIX-AGENT-BRIEF.md). It ends with called/covered/verified/unobs/unported per census system (`--top N`);
`--systems` prints only that table, every system, at `--rev`. `unobs` = uncovered methods listed in
`data/census/unobservable.txt` (no server-side observable effect: analytics, EAC, rendering, logging; one
`Type.Method  # reason` per line, the reason from xref, doubtful ones never listed); they count as called,
never as unported, and a summary line says how many listed names got tagged or left the census.
`porttags unported [--top N] [--md]` ranks the rest by calls, with a by-type rollup
(research/census/top-unported.md); `porttags unvectored` lists wired (coverage-hit) covered methods without
a vector file (PROBES.md § Passive capture). Regress fixes, pins and timing work don't
move it; a tag sweep over existing code does (`porttags1`, 2026-11-20), so read jumps against
`+lines`. Methods new since the census build don't count until `rsre census` reruns.

### Pins ratchet (`porttags pins`, `data/pins.toml`)

Each `rsf.pins` section the server reads (`porttags/src/pin_sections.rs`: the keys of
`gather::pins::Full`, through `#[serde(flatten)]`; a `…Pins` field's keys as `field.key`, e.g.
`clock_ticks.turret`) has one entry in `data/pins.toml`: `[pins]` with the vanilla `Type.Method`s
it stands in for (globs as in data/systems.toml; `rsre packet`/`census` mark them "pinned"), or
`[none]` with why it replaces no method (replay plumbing, engine timing, pre-window state). Their
union is the pinned-method count. `porttags pins [--base origin/master]` (a fixgate stage, so also
merge-wave's `--test` gate) fails when a method is pinned in the working tree but not at the merge
base without a commit trailer `Pin-Add: <Type.Method>: <why it can't be seeded>` in merge-base..HEAD
(a swap counts as an add; moving a method between sections does not), and when a section is
read but unmapped or mapped but no longer read. Removed methods are listed as progress. Seeding
(`draws`, the per-site streams) is the alternative a trailer argues against.

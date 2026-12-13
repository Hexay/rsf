# replay — regression set
Reference for docs/net/REPLAY.md (read its § Which tool first).

## Regression set (`task regress`, `regress/`)

```
task regress:pin -- <run-dir> <name> [--map F] [--colliders F] [--note T] [--from-mark L --to-mark L]
task regress -- [name…] [--update | --accept REASON] [-j N] [--keep N]   # = replay regress run; -j 4 default (outside locked.sh gate: one filtered slot, -j 1)
```
Captured windows (a botfarm scenario dir or `repro` `r<n>`) that must not get worse.

- **pin** copies tap.jsonl, window.sav, rand.jsonl, probe.jsonl and the world's `.map` (default
  `<run-dir>/../vanilla*/*.map`) into `out/regress/<name>/` (reflinks), replays it once and writes
  `data/regress/<name>.toml`: botfarm's replay flags (marks `start-<n>`/`end-<n>`, members as moderators), a
  blake3 per file, and `[expect]` = today's numbers.
- **run** replays every entry in parallel into `out/regress/<name>/last-<worktree>-<pid>/` (log `.log` beside
  it; `out/` is shared, so per checkout and process). "The newest run" is always your checkout's:
  `out/regress/<name>/mine` in firstdiv/statediff/randdiff/joins paths, or `replay regress mine <name>`; none of
  yours is an error; older `last-<pid>` dirs work when passed explicitly.
- **Verdicts**, one line each: `PASS`, `FAIL` (a ceiling exceeded, or an `absent` cause back), `MISSING` (a
  pinned file gone or changed: re-pin, never skipped), `ERROR`; exit 0 only when all pass.
- **Prune:** each run keeps every entry's newest 3 runs plus those of live pids and leased runs (`--keep N`,
  `RSF_REGRESS_KEEP`, or `regress prune [--keep N]`). A script that reads run dirs after its run exits sets
  `RSF_REGRESS_LEASE=$$`: each dir's `.lease` holds while that pid lives, ≤24 h (`regress/lease.rs`).
- **Ratchet:** `max_differ`, `max_unmapped`, `max_kicked`, `max_unequal_probes` only go down (`--update` lowers
  them). `causes` is the list at the last pin/update; a cause gone by the next `--update` (or between the
  capture's own replay and the pin) joins `absent`, matched as a substring of `<kind> @ <target>: <reason>`.
- **Loosening** is `--accept "<reason>" <name…>` (names required): ceilings reset to the current numbers,
  returned causes leave `absent`, and the reason plus what it let through goes into `[expect] accepted`
  (re-saves drop TOML comments). Only for a reviewed trade, e.g. a fix that pairs more actions and so exposes
  other areas' causes.
- **kicked** counts only kicks vanilla's window lacks: each pairs with an unused in-window kick of the same
  user and reason in the pinned `vanilla.log` (`regress/kicks.rs`), shown as `(+N as vanilla)`. Without a log
  every kick counts.
- **End saves:** an entry with a pinned `window.end.sav` replays with `--save-end` (STATEDIFF.md § World-state diff).
- **Live animals:** `live_animals = true` under `[replay]` (trial on all: `RSF_REGRESS_LIVE_ANIMALS=1`) runs
  ours' animal AI instead of pins (docs/server/AI.md § Server). Only for captures whose `rand.jsonl` has
  `gen2_state` records; elsewhere `run` marks the entry `WARN` and refuses `--accept` (`entry::check_live`),
  and `regress pin … --live` refuses the capture.
- **Server args:** `RSF_REGRESS_SERVER='+rsf.trace F'` adds them to every entry (part of the cache key like
  every `RSF_*` var); an entry's own `server = [...]` under `[replay]` goes after it.
- **Staged truth:** `RSF_REGRESS_TRUTH=<dir>` replays on a staged dump; for a data A/B use `ab-bytes.sh
  --trial-truth` (docs/truth/TRUTH-EXTRACTOR.md § Trial truth).
- **Framed set:** `data/regress-framed/` holds frame-recorded twins (ClockTap `frames`/`needs`, calldiff
  `frame` probes; research/recapture-handover.md) kept out of waves, full A/Bs and `ab-needed`, which read only
  `data/regress/`. Run or pin them on demand with `RSF_REGRESS_SET=data/regress-framed replay regress run|pin …`.
  Both sets share the store `out/regress/<name>/`, so a name lives in one set only (`entry::check_unique`
  refuses a duplicate); moving an entry between sets is a `git mv` of its toml.

### Outcome cache (`regress/cache.rs`)

A `--fast` window replay is deterministic, so `run` stores each entry's numbers in
`out/regress/<name>/cache/<key>.json` (newest 6 kept) and reuses them: the key hashes the replay
binary's bytes, the entry's `[replay]` section and pinned checksums, the bakes it reads
(`out/{truth,physics,building,combat,climate,occlusion,ledger}`, by path + size + mtime), every
`data/` file outside `data/regress/`, `data/regress-framed/` and data/replay-sendcount-known.toml, `STATEDIFF_EXAMPLES` and every `RSF_*` env var set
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
deliveries over the window: vanilla's tap.jsonl stamps, warped onto `Time.time` like the run's (`warp.rs`;
raw wall stamps ended vanilla's window 10–25 s early), from `window.start` to `end`, ours' ours.jsonl over the same length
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
a fix agent; the full set runs once per wave.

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
- `crates/rsf-unity/src/` (`porttags/src/unity.rs`): each `/// port:` fn carries `#[cover]` (rsf-port),
  recorded through `rsf_vectors::cover` (`coverage.json` `unity_cover`). A line in a `#[cover]` fn
  (doc lines and attributes too) → its tag; any other code line → ALL. An entry whose coverage
  predates `unity_cover` is picked ("no rsf-unity coverage");
- other crates' `src/main.rs`, `src/bin/`, `examples/`, `benches/` (not linked into the replay) and
  `select::UNREACHED` (linked, never run by a replay: rsf-client's bot driver) → nothing;
- tools/replay judge code (regress parent's run/mod/cache/slot/lease/verdict files, not spawn.rs, which builds
  the child's command; statediff/ but its `mod.rs`, randdiff/, report.rs) and data/replay-sendcount-known.toml → nothing (porttags `judged.rs`;
  proof: research/speed/gate-throughput.md § Judge modules);
- **ALL** for any other workspace crate the replay binary links (`cargo metadata`: tools/replay,
  capdiff, rsf-net, rsf-physics, rsf-antihack, rsf-port, …), `data/` outside `data/regress/`,
  `Cargo.lock`, `Cargo.toml`, `rust-toolchain.toml`;
- selected: entries whose coverage holds a changed tag, plus every `rng_canary` entry, every
  entry whose toml changed and every entry without coverage yet. Prints `ALL` or the names.

`tools/fixgate.sh` runs only those (its `select` line names the count); `FULL=1` runs all, and only
a full green gate is stamped. `tools/merge-wave.sh` always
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

**Perf-only changes**: the bar is byte-identical run dirs, not regress PASS: an order change inside a
frame (sends, draws) passed every entry once and only a byte compare caught it. Which entries and which
binaries: FIX-AGENT-BRIEF.md § Before pushing.
`tools/ab-bytes.sh <A> <B> <entry>…` prints `same|DIFF` per `.jsonl`/`.sav`/`.json` output and `statediff --ab`, and exits
1 on any DIFF. It keeps report, summary and DIFF/ERROR entries' run dirs only (tools/README.md § A/B run dirs). An entry a side ERRORs on prints why from its per-entry log (`timeout`, `panic: <site>
<message>`, else the log's last line); a missing binary exits 2. A moved call site can change a `site` line number in `det-spawns.jsonl`: check
that diff by hand. Master binaries: `out/bin/<sha>/replay`. A DIFF counts only if the base
binary run against itself (`ab-bytes.sh <base> <base> <entry>`) is identical.
Output-digest cache: every side ab-bytes replays stores its outputs' sha256 in `out/ab-cache/<entry>/<key>.sums`
(`<key>` = `replay regress key <entry>`, the outcome cache's key; newest 200 kept). An entry whose A key
has sums and whose fresh B outputs all hash the same prints `== <entry> cached:<key>` and `same` lines
with no A replay and no statediff. **Decision (2026-12-09, reverses 2026-11-24's "a verdict never rests on a hash
mismatch"):** when B's hashes differ, the entry is `== <entry> sums:<key>` DIFF with the per-file `same|DIFF` list
under the judge's equivalences, and A is not replayed. The verdict is the same either way, and statediff is how a
change gets traced. A was being replayed only for statediff, costing up to 4216 s of gate per A/B
(research/speed/gate-sinks.md). `tools/ab-bytes.sh --explain <dir> [entry…]` (≤12, small lane) replays both sides of
those entries with statediff into `<dir>/explain-<stamp>`. Missing sums, a B ERROR or a binary without `regress key`
still replay A and compare as above. Hits are chosen before B stores,
so `<base> <base>` compares this run with an earlier one; once that control is all same, a later one with
the same key prints `== <entry> control:<key>` and replays neither side (`<key>.ctl`). Sums are ~1 KB each.
`AB_CACHE=0` turns it off.
**Coverage-selected A/B** (`tools/ab-covsel.sh`, A/Bs over 12 entries). Each stored side also keeps its
`coverage.json` as `<sha>.cov.gz`. At queue time, `porttags select --strict` maps the diff A..B, where both binaries
are clean commits and A is an ancestor of B. Only a changed line inside a port fn selects, by tag. Anything else
selects every entry: another fn, an item, a const, a line outside fns, a linked crate, data/ or Cargo.*.
An entry is not replayed on either side when its cached A key is unchanged in the hold and its A coverage holds none
of the changed tags. Its summary verdict is `unreached`, and the trailer still counts it. `AB_COVSEL=0` turns this off.
Retro check (`tools/covsel-audit.sh`, 2026-12-08), over 102 full A/Bs with kept DIFF run dirs:
- 0 DIFF entries were missed.
- Only 2 A/Bs narrowed. In 70 of the 100 that didn't, a non-port fn had changed.

### Determinism (`tools/det-twice.sh`)

`tools/det-twice.sh <replay> <out-dir> [-j N] [entry…]` (no entries = all) runs one binary's
`regress run --fresh` twice under one gate hold, moves both sides' run dirs to `<out-dir>/{a,b}/`
and compares every file (run-dir names normalized), printing `DIFF <entry> <file>`; ~8 min for all
entries at `-j 5`. Every entry must be 0 differing: run it after any change to iteration order
(HashMap/HashSet walks, bevy queries, sorts with ties). A diff is intermittent: one clean sweep
proves little for a suspected cause, repeat the entry. The script takes the gate once for the whole compare
(small class ≤12 entries, med ≤100: tools/locked.sh header). Merge `origin/master` before the first compare and
compare against `out/bin/<merged base>/replay`; a merge after a clean compare means compiling and comparing again.

### Port progress (`porttags progress`, `task port:progress`)

The porting metric: how many of the methods vanilla calls (`out/census/<build>.json`) carry a
`/// port:` tag on master, per `--step` hours (default 24) since `--since` (default 14 days), also
weighted by call count, with the newly tagged count per step. `--merges` adds each first-parent
merge's new tags and how many of them vanilla calls, then the share of merges that tagged none.
Covered = tagged. Verified (at `--rev`, after the table) = every vector of the body that runs passes with at
least one paired value (`proving`, rsf_vectors::paired; the hand port, else the emitted body when the hand
one is unported), or oracle-proven (data/oracle/proven.tsv, docs/oracle/BATCH.md); skips-only or any fail
don't count, and a failing recorded vector outranks an oracle pass (listed apart: explained by known.txt, or not).
The count before 2026-12-13's rules (BATCH.md § Proof) is printed beside it. The funnel (funnel.rs) counts ported
methods with a recorded input, runnable, passing and verified; its replay-hit line is never evidence. Read from status files, never by rerunning (tools/porttags/src/passing.rs): `--status F`
(default the nearest first-parent `out/vectors-status/<sha>.json`, which `tools/vector-check.sh` writes on a
clean HEAD, else the wave's rsf-server-only `out/vectors-baseline/<sha>.json`) and `--emit-status F`
(default the `.emit.json` beside it: `VECTOR_CHECK_EMIT=1 tools/vector-check.sh`). The table's column,
printed beside it as "with vectors", is the old metric: covered with a `data/vectors/**/<T.M>.jsonl` at that
rev, plus (last row only, `*`) a hit in one regress run's coverage: `--coverage FILE|DIR|last-<wt>-<pid>`, by default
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

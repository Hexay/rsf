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
  blake3 per file, and `[expect]` = today's numbers. Re-pinning an existing entry: MERGING.md § Regress installs.
- **run** replays every entry in parallel into `out/regress/<name>/last-<worktree>-<pid>/` (log `.log` beside it).
  Your checkout's newest run: `out/regress/<name>/mine` in firstdiv/statediff/randdiff/joins paths, or
  `replay regress mine <name>`; none of yours is an error.
- **Verdicts**, one line each: `PASS`, `FAIL` (a ceiling exceeded, or an `absent` cause back), `MISSING` (a
  pinned file gone or changed: re-pin), `ERROR`; exit 0 only when all pass.
- **Prune:** each run keeps every entry's newest 3 runs plus those of live pids and leased runs (`--keep N`,
  `RSF_REGRESS_KEEP`, or `regress prune [--keep N]`). A script that reads run dirs after its run exits sets
  `RSF_REGRESS_LEASE=$$`: the dirs stay while that pid lives, ≤24 h (`regress/lease.rs`).
- **Ratchet:** `max_*` ceilings only go down (`--update` lowers them). `causes` is the list at the last pin/update; a
  cause gone by the next `--update` (or between the capture's own replay and the pin) joins `absent`, matched as a
  substring of `<kind> @ <target>: <reason>`.
- **Loosening** is `--accept "<reason>" <name…>` (names required): ceilings reset to the current numbers, returned
  causes leave `absent`, and the reason plus what it let through goes into `[expect] accepted` (re-saves drop TOML
  comments). Only for a reviewed trade; on a branch, use the `Regress-Accept` trailer (MERGING.md § Trailers).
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
- **Staged truth:** `RSF_REGRESS_TRUTH=<dir>` replays on another full truth dump (prove.sh: both sides, FASTGATE.md § Baseline).
- **Framed set:** `data/regress-framed/` holds frame-recorded twins (ClockTap `frames`/`needs`, calldiff
  `frame` probes; research/recapture-handover.md), which no gate runs. Run or pin them with
  `RSF_REGRESS_SET=data/regress-framed replay regress run|pin …`. Both sets share the store `out/regress/<name>/`,
  so a name lives in one set only (`entry::check_unique`); moving an entry between sets is a `git mv` of its toml.

### Outcome cache (`regress/cache.rs`)

A `--fast` window replay is deterministic, so `run` stores each entry's numbers in
`out/regress/<name>/cache/<key>.json` (newest 64 kept) and reuses them. The key hashes the replay binary's bytes (it is
also the judge and, but for det entries' `-physx` child, the server), the entry's `[replay]` section and pinned
checksums, the store files the child reads that `[files]` doesn't pin (`vanilla.log`, `window.navmesh`, end save: by
content), the bakes it reads (`out/{truth,physics,building,combat,climate,occlusion,ledger,nav}`: their files and build-named dirs
such as `26139947/`; another dir there, e.g. an agent's `out/physics/buoy/`, is scratch and not keyed), the files under
env-named paths (`RSF_REGRESS_TRUTH`, `RSF_REGRESS_COLLIDERS`, …), libRustNative and the entry's colliders (by path +
size + mtime + ctime + inode), every `data/` file outside `data/regress/`, `data/regress-framed/`,
data/replay-sendcount-known.toml and `data/replay-unread.txt`'s paths, `STATEDIFF_EXAMPLES` and every `RSF_*` env var
set (not the `NEUTRAL` ones). Ceilings are judged fresh and pinned files verified on every run; a reused line ends
`[…s cached]` and has no run dir. An entry with `noise_payload`/`noise_state` is never served from the cache: one
cached sample would stand for every later run.

- `--fresh` replays anyway (for a run dir you want to read).
- `--cached-only` replays nothing: exit 3 when any entry misses, else the normal verdict. `tools/fixgate.sh` tries it
  before taking the gate lock.
- Gotcha: the key trusts the binary, not the commit. Anything that caches binaries per commit must hold a lock over
  checkout + build + copy (`tools/replay-at.sh` does).

### Tile cache (`rsf-nav build/cache.rs`)

A det child reads the navmesh tiles libRustNative built before from `out/navtiles/` (`det run --navtiles <dir>`; window
replays build none, a server never turns it on). Key: every byte the native build gets (params, tile, bounds, triangles,
areas, door volumes, knobs), the library, libm and the CPU's flags. The collect and the landing frame stay ours' own; only
the native call is skipped. Files carry their own hash: a short or corrupt one is built again. Failed builds aren't
stored. Each run drops the oldest tiles once the dir passes 2 GiB. The child's log ends `det: navmesh tiles: N read, N
built, N failed`. `RSF_REGRESS_NAVTILES=<dir>|off` moves it or turns it off.

### Send counts (`sendcounts.rs`, `regress/sendcount.rs`)

Each replayed entry also counts, for every entity idmap.json pairs, each S2C message type's deliveries over the
window: vanilla's tap.jsonl stamps, warped onto `Time.time` like the run's (`warp.rs`), from `window.start` to `end`;
ours' ours.jsonl over the same length from `ours_origin`; paired connections only, RPCs per name. A row is one side
sending ≥3× the other and ≥50. Rows group by prefab + message + the side sending more;
data/replay-sendcount-known.toml holds the known groups with their worst ratio, owner and reason. An entry FAILs
(`WORSE: sendcount new|worse …`) on a group outside it or a ratio > 1.5× the group's `worst`. A full run (no names, no
`--quick`) with no ERROR/MISSING prints the known groups no entry trips any more: delete them. Ids loaded from
window.sav that idmap.json omits pair to themselves; a vanilla id sharing its ours id with another is dropped (the
identity pair, else the lowest vanilla id, keeps it). A run missing idmap.json or a capture is not counted; its line
ends ` — sendcounts skipped: <why>`. `replay sendcounts <run dir>… [--ratio R] [--min N]` prints one run's rows.

### Outside the windows (`outside/`, `outside≠` in the line)

An action's window ends at the next action or after 1.5 s, and inside it an `update` counts only on the action's target,
flags and sync vars never. `outside` reports every server packet no window judged. **It judges nothing**: no verdict,
total, payload≠ or first divergence reads it.
- Pairing: per connection and per stretch from one action to the next, as multisets of (kind, entity through idmap.json).
  Keys only, no bytes, no time tolerance. A left-over whose counterpart is left over in the same or the neighbouring
  stretch or window is `shifted`: printed, not equal. An entity without a counterpart is `unpaired`: not compared.
- Rows: `linked` (the entity was the target of some connection's RPC before), `own` (the viewer's player), `no_entity`,
  `other`, `far_spawn` (over 12 m off), `before_first` (before the connection's first action). Movement, group changes and
  `events::NOISE` are totals per kind (`ambient`).
- "last command on it" is a link by entity and time, never a cause.
- The line's `outside≠ L linked/O other (+U unpaired)`: `only` packets of `linked`; of `own`, `no_entity` and `other`;
  unpaired packets of those four rows. Both sides counted. Far spawns and what precedes the first action are in
  report.txt and report.json (`outside`, per run and per connection) alone.
- `recipient_unknown`: vanilla's packets the tap recorded without recipients, counted for every session.
- `replay outside <run dir>… [--entries out/regress] [--json F] [--lines N]` makes the section for runs already made
  (`--lines`: differences listed per connection, 20 in a replay). Gotcha: it maps an action's target through idmap.json, a replay through the connection's own remap; the two can differ.

### Quick tier (`regress run --quick <area>`)

Runs the entries of one area plus every `rng_canary = true` entry. An entry's area is its `area` field, else its name
up to the first `-` without trailing digits (`combat2-eats-s18` → `combat`); `regress pin … --area A` sets it. Use it
as a fix's inner loop.

### Selective gate (`tools/porttags`, `#[hit]`)

Every non-const `/// port:` fn of rsf-server carries `#[crate::probe::hit]` (or `#[port]`, which sets the same bit): a
static flag set on its first call, listed at exit by `rsf_server::probe::write_hits` when `RSF_COVERAGE=<file>` is set.
`regress run` sets it per replay and keeps the newest plain (non-canary) replay's list as
`out/regress/<name>/coverage.json`. `porttags lint` (a fixgate stage) fails on a port fn without the attribute;
`lint --fix` adds it. It also fails a `/// port:` line naming several methods (SERVER.md § Port ledger convention) and
any `cfg(test)` under `crates/rsf-server/src` (SERVER.md § Tests).

`porttags select [--base origin/master] [--head REV] [-v]` maps the diff merge-base..head (the
working tree plus untracked files without `--head`) to entries:
- a changed line inside a port fn → that tag (a nested helper counts as its fn);
- inside another fn, or a struct/enum/field/const → the port fns a name-level call graph of
  rsf-server reaches (`porttags/src/graph.rs`): fns naming it, climbing through non-port ones up
  to 4 levels, plus the port fns each non-port fn on the way calls directly. `module::name` paths resolve exactly; a
  bare name only when few fns define/name it, else within its file. Reaching nothing → ALL;
- another item-level line → the file's tags (none → ALL); `use`/`mod x;` lines, blank and
  comment lines, `#[cfg(test)]` items and `tests.rs`/`*_tests.rs`/`tests/` files → nothing;
- `crates/rsf-io/src/device/` (`porttags/src/io.rs`): rsf-io's `traced` names are coverage tags too
  (`rsf_io::cover`; `coverage.json` `io_instrumented`). A line in a fn → its `traced` literals; one in a fn without
  any, or outside fns → every device file's; `mod.rs`/`virt.rs` (kind map, dispatch) → ALL;
- `crates/rsf-unity/src/` (`porttags/src/unity.rs`): each `/// port:` fn carries `#[cover]` (rsf-port),
  recorded through `rsf_vectors::cover` (`coverage.json` `unity_cover`). A line in a `#[cover]` fn
  (doc lines and attributes too) → its tag; any other code line → ALL;
- other crates' `src/main.rs`, `src/bin/`, `examples/`, `benches/` (not linked into the replay) and
  `select::UNREACHED` (linked, never run by a replay: rsf-client's bot driver) → nothing;
- tools/replay judge code and data/replay-sendcount-known.toml → nothing (porttags `judged.rs`). To add a file there,
  show that it writes no `.jsonl`/`.sav`/`.json` output and runs only in the regress parent, in a child after its last
  output write, or in another subcommand;
- `data/` files listed in `data/replay-unread.txt` (no regress child opens them, by strace) → nothing;
- **ALL** for any other workspace crate the replay binary links (`cargo metadata`), `data/` outside `data/regress/`,
  `Cargo.lock`, `Cargo.toml`, `rust-toolchain.toml`;
- selected: entries whose coverage holds a changed tag, plus every `rng_canary` entry, every entry whose toml changed
  and every entry without coverage (or whose coverage predates the io or unity tags). Prints `ALL` or the names.

`tools/fixgate.sh` runs only those; `FULL=1` runs all, and only a full green gate is stamped. The fast gate samples
from them (FASTGATE.md § Sample cap). The nightly runs every entry, which catches what the name graph misses: trait
dispatch, closures stored and called elsewhere, a bare common name used outside its file.

**VECTORS**: fixgate's test stage sets `RSF_VECTORS_STATUS`, so `crates/rsf-server/tests/vectors.rs` writes per-fn
pass/fail/skip counts to `out/gate/<run>/vectors.json`, and `select --vectors <it>` prints `VECTORS` when the diff maps
to tags only and each passes ≥ 2 vectors (`porttags/src/vectors.rs` `MIN_PASS`) with no fail (a known.txt fail counts)
or skip. Fixgate then skips regress; `FULL=1` ignores it.

**Baseline**: `tools/vector-check.sh` writes `out/vectors-baseline/<sha>.json` after each landing. fixgate passes the
nearest first-parent one of the merge base as `RSF_VECTORS_BASELINE`, and the test fails a fn that passes fewer vectors
than there while still having them, unless known.txt lists the vector.

**Vector-Skip**: `porttags lint` also fails a port tag new since merge-base(`--base`, HEAD) that `out/census/*.json`
shows vanilla calling and that has no `data/vectors/server/**/<T.M>.jsonl`. Capture vectors (PROBES.md § Vectors), or
put `Vector-Skip: <T.M>: <why>` in a commit message. Without a census the check is skipped with a note.

### Byte compare (`tools/ab-bytes.sh`)

For a change that must move no byte (perf, a query reshape): a regress PASS misses in-frame reorders of sends or draws.
```
[AB_J=7] tools/ab-bytes.sh <replay-A> <replay-B> <entry>…
tools/ab-bytes.sh --baseline out/baseline/<master sha> <replay-B> <entry>…
```
Get A with `tools/replay-at.sh <merge base>`, or let master's baseline stand for it (`tools/baseline.sh get <merge base>`;
`tools/prove.sh` does this): only B runs. Each side replays once under the gate lock, timeouts once more at -j 2, and every
`.jsonl`/`.sav`/`.json` output is hashed (what is left out: its header). Prints `same|DIFF|ERROR <entry>[: files]`; results in
`out/ab-runs/<stamp>/`, run dirs kept for DIFF entries: read them with `replay statediff --ab <a> <b>`. Exit 0 all same,
1 not, 2 nothing compared. A DIFF counts only if `ab-bytes.sh <A> <A> <entry>` is all `same`.

### Determinism (`tools/det-twice.sh`)

`tools/det-twice.sh <replay> <out-dir> [-j N] [entry…]` (no entries = all) runs one binary's `regress run --fresh` twice
under one gate hold and byte-compares every file, printing `DIFF <entry> <file>` (run dirs of differing entries stay in
`<out-dir>/{a,b}/`). Every entry must be 0 differing: run it after any change to iteration order (HashMap/HashSet
walks, bevy queries, sorts with ties). Gotcha: a diff is intermittent; repeat a suspected entry, one clean sweep proves
little.

### Port progress (`porttags progress`, `task port:progress`)

How many of the methods vanilla calls (`out/census/<build>.json`) carry a `/// port:` tag on master, per `--step` hours
(default 24) since `--since` (default 14 days), also weighted by call count. `--merges` adds each first-parent merge's
new tags. Methods new since the census build don't count until `rsre census` reruns.

- **Covered** = tagged.
- **Verified** (at `--rev`) = every vector of the body that runs passes with at least one paired value (`proving`,
  rsf_vectors::paired; the hand port, else the emitted body when the hand one is unported), or oracle-proven
  (data/oracle/proven.tsv, docs/oracle/BATCH.md § Proof). Skips-only or any fail don't count, and a failing recorded
  vector outranks an oracle pass. Read from status files (`tools/porttags/src/passing.rs`): `--status F` (default the
  nearest first-parent `out/vectors-status/<sha>.json`, else `out/vectors-baseline/<sha>.json`) and `--emit-status F`
  (default the `.emit.json` beside it), both written by `tools/vector-check.sh`.
- **Funnel** (funnel.rs): ported methods with a recorded input, runnable, passing, verified. Its replay-hit line is
  never evidence.
- **With vectors** (the table's column): covered with a `data/vectors/**/<T.M>.jsonl` at that rev, plus (last row only,
  `*`) a hit in one full regress's coverage: `--coverage FILE|DIR|last-<wt>-<pid>`, by default the newest nightly's
  `out/nightly/<stamp>/coverage.json` whose `head` is `--rev`, else every `out/regress/*/coverage.json` with a warning.
- **Unobs**: uncovered methods listed in `data/census/unobservable.txt` (no server-side observable effect; one
  `Type.Method  # reason` per line, never a doubtful one); they count as called, never as unported.
- `TODO(exact)` = such lines under `crates`/`tools` at the rev.

It ends with called/covered/verified/unobs/unported per census system (`--top N`); `--systems` prints only that table.
`porttags unported [--top N] [--md]` ranks the rest by calls, with a by-type rollup; `porttags unvectored` lists wired
covered methods without a vector file (PROBES.md § Passive capture).

### Pins ratchet (`porttags pins`, `data/pins.toml`)

Each `rsf.pins` section the server reads (`porttags/src/pin_sections.rs`: the keys of
`gather::pins::Full`, through `#[serde(flatten)]`; a `…Pins` field's keys as `field.key`, e.g.
`clock_ticks.turret`) has one entry in `data/pins.toml`: `[pins]` with the vanilla `Type.Method`s
it stands in for (globs as in data/systems.toml; `rsre packet`/`census` mark them "pinned"), or
`[none]` with why it replaces no method (replay plumbing, engine timing, pre-window state).
`porttags pins [--base origin/master]` (a fixgate stage) fails when a method is pinned in the working tree but not at
the merge base without a trailer `Pin-Add: <Type.Method>: <why it can't be seeded>` (a swap counts as an add; moving a
method between sections does not), and when a section is read but unmapped or mapped but no longer read. Seeding
(`draws`, the per-site streams) is the alternative a trailer argues against.

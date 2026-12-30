# replay — a vanilla session, re-sent to rsf-server

`tools/replay` takes a vanilla tap capture (botfarm/repro bot windows, or a real-client session from
docs/corpus/CORPUS.md), boots rsf-server in-process on loopback with the same map and save, re-sends the
client's packets on the original timeline and diffs our responses against vanilla's, per client action.
The oracle is vanilla's own reply to the exact same input; the first divergence is the bug.

```
cargo run --profile sim -p replay -- <vanilla tap.jsonl> [--out DIR] [--life N|all] [--until SECONDS]
    [--session first|last|#N|<conn>|all|<list>] [--from-mark L] [--to-mark L]   # replay/SESSIONS.md
    [--map F] [--save F] [--truth DIR] [--colliders F|none] [--allow data/replay-allow.toml]
    [--pins false] [--server "+k v …"] [--server-log F] [--fast] [--probes F|none]   # probes: PROBES.md
```

**Modes.** `--fast` (the tasks' default; `RT=1` for real time) is lockstep (`fast.rs`): the server's `Sim`
in-process on a virtual clock, no RakNet, client packets as `NetEvent`s with a fixed 1 ms delay, log and
capture stamped `epoch0 + sim time` (`fast::EPOCH`). It is bit-for-bit deterministic
(`tools/det-twice.sh`) and load-independent, and takes seconds. Gotcha: keep anything that feeds
the sim off the wall clock, and tie-break HashMap-order picks by id (a wall-clock epoch moved 6–17 botfarm
actions run to run). Build with `--profile sim`. Lockstep does not exercise RakNet (framing, splits,
ordering, resends): run real time (`drive.rs`) for those, and before trusting a lockstep-only result.

Defaults are build 26139947's data (`rsf_server::config::DEFAULT_*`; other builds: SERVER.md § Subsystem
index). The handshake sends vanilla's GiveUserInformation with our `rsf_net::PROTOCOL`; codecs are the
current build's (docs/proto/PROTO-PIPELINE.md). Corpus tasks (`task replay`, `task replay:new`)
need out/corpus (absent on the Linux devbox; docs/corpus/CORPUS.md).

An NPC sentry's gun turns by vanilla's recorded `dt` of each aim step (`AutoTurret.UpdateAiming`, docs/net/TAP-CLOCKS.md); without the records it turns every frame.

Reference, by topic (docs/net/replay/): HOW-IT-WORKS.md (session, handshake, remap, pins, diff,
allow-list) · SESSIONS.md (several sessions, marker windows, frame grid) · REGRESS.md (regression set,
cache, quick tier, selective gate, port progress, pins ratchet) · CHECKPOINTS.md · STREAMS.md (draw log,
spawn stream, first divergence, actions, joins, groups, canaries) · STATEDIFF.md (world-state diff,
watch) · FASTGATE.md, WIRE-JUDGE.md, NIGHTLY.md (how a push is judged) · MERGING.md (trailers, bisect, installs) ·
DET.md, DET-LOOP.md (det scenarios).

## Which tool

| Question | Tool (section) |
|---|---|
| Which port-tagged call first differs (missing, extra, other args/return), and on which caller path? | `replay calldiff gen` probes on a repro run, then `replay calldiff <run dir> --user <id>` (replay/CALLDIFF.md) |
| calldiff named a fn whose args or return differ: which statement inside it? | `task stepdiff -- <Type.Method> --input <the line calldiff prints>`, before reading code by hand (docs/oracle/STEPDIFF.md) |
| Which client action first diverges from vanilla, and why did ours reject it? | `replay` report, `rsf_server::validate` lines (replay/HOW-IT-WORKS.md § How it works) |
| Did my change move regress entries? | `regress run <entries>` (§ Regression set) |
| I know where a window diverges: replay only from just before it, over and over? | `regress checkpoint <entry> --at-firstdiv` → `<entry>@<k>`, then `tools/retry.sh <entry>@<k>` (§ Checkpoints) |
| Which master commit made an entry fail? | `tools/regress-bisect.sh` (replay/MERGING.md § Bisect) |
| Does a change that must move no byte move one? | `tools/ab-bytes.sh <A> <B> <entry>…` (replay/REGRESS.md § Byte compare) |
| Entries moved by 1–3 after a change: which draws changed? | `replay randdiff <A> <B>` (replay/STREAMS.md § Draw log) |
| Which vanilla draw sites does ours miss or move? | `replay randdiff <vanilla> <ours>` (replay/STREAMS.md § Draw log) |
| Which SubFill spawn tries (height, filter, placement cast, radius, post filters) differ from vanilla's, all at once? | `RSF_TAP_FILL=1` det recording, then `tools/fillcheck.sh <entry> <det-fill.jsonl>` (replay/FILLCHECK.md) |
| Which entity was taken, spawned, parented, placed or killed differently? | `replay spawndiff` (replay/STREAMS.md § Spawn stream) |
| What is entity X's / a static's value each frame on both sides, and where does it first differ? | `RSF_WATCH='ids=…;prefab=…;statics=…;fields=…'` on repro up/run (and on the replay), then `replay statediff --watch <vanilla dir> <replay out> [--skip …] [--around N --ent id --field path]` (replay/STATEDIFF.md § Watch) |
| Who calls X, and what do X's callees see, on both sides? | probes.toml `stack = N` + `callees = 1` (botfarm/repro expand it; `within` scopes the children), and on ours `--server "+rsf.trace F"` for #[hit]-only fns: one repro run + one replay (PROBES.md § Call chains, § Trace) |
| When did each join's EnterGame(s) and update frames run, ours vs vanilla, on one clock? | `replay joins <last-pid dir>` (replay/STREAMS.md § Joins) |
| At which frame, in which stream (draws, watched values, `wire` send order), do two runs or a window and vanilla first part? | `replay firstdiv <A> <B \| last-<pid>>` (replay/STREAMS.md § First divergence) |
| A watched value's whole series, every frame it differs, or whether an entity is a replay-pinned puppet? | `replay statediff --watch … --series all\|diff [--static P \| --ent id --field P] [--max N]`; `fields=rsf.pinned` (replay/STATEDIFF.md § Watch) |
| Which saved field differs at the end of a window? | `replay statediff` (replay/STATEDIFF.md § World-state diff) |
| Which saved fields differ between two runs of one regress entry? | `replay statediff --ab <last-A> <last-B>` (replay/STATEDIFF.md § Diff engine) |
| What do probe.jsonl / trace.jsonl / watch.jsonl hold, floats decoded, for one fn/entity/field? | `replay probes <file\|dir> [--trace] [--fn S] [--ent N] [--field P] [--t a-b]` / `replay watch <file\|dir> [--ent N] [--field P] [--static P]` (PROBES.md § Reading records, replay/STATEDIFF.md § Watch) |
| Which entity did ours' traced fn act on, what did it return, at which pins' clock time? | `--server "+rsf.trace F"`: `Entity` params as net ids, `ent` = the first, `ret` always, `pt` (PROBES.md § Trace) |
| Line up ours' watch frames with vanilla's on vanilla's clock? | `statediff --watch --by vt` (ours' `vt` stamps; replay/STATEDIFF.md § Watch) |
| Re-arm vanilla probes without a restart? | `repro run --probes F` / RCON `rsf.probes F` (PROBES.md § Re-arming a running vanilla) |
| Which messages did each side send after action N, when, and did one land just past its window? | `replay actions <report.json \| replay out> [--action N\|A-B] [--all] [--conn C]` (replay/STREAMS.md § Actions) |
| Which entities does a `.sav` hold near a point (prefab, net id, pos, children)? | `replay sav near <file.sav> x z r [--prefab S]` (`sav.rs`) |
| Which fields differ between two `.sav` files, by net id? | `replay sav diff <a.sav> <b.sav>` (`sav.rs`) |
| Is a result iteration-order dependent? | `regress run --canary` (replay/STREAMS.md § Order canaries) |
| Is our port of a pure/native vanilla fn bit-exact, and on which inputs does it differ? | `data/oracle/<name>.toml` + `SERVER_DIR=<clone> task oracle:run`, then `task oracle` (TRUTH-EXTRACTOR.md § Oracle) |

## Join snapshot order

Send order is judged by det entries' `sends` stream (replay/DET.md § Judge): byte-exact, a same-frame swap is a
divergence. Window replays don't judge order (an action compares its key multisets; payload≠ pairs by key and
entity). Two exceptions: § Threaded snapshot order, and this one. Vanilla sends a joining player's snapshot from
thread-pool tasks racing the main thread (`server.useplayerupdatejobs 3`, `SendSnapshotsAsync` batches), so its order
there differs between two runs.
- **Span**: on the joining connection, the sends strictly between its first `StartLoading` RPC (PlayerInit) and the
  next `FinishLoading` RPC (EnterGame). A side without both is judged exactly. This rule leaves later
  spans (respawns), other connections and every send outside the span exact.
- **Streams**: batches can't be recovered from a capture, so one stream per entity id (Entities, EntityDestroy,
  GroupChange, RPCMessage) and one main stream for the rest (GroupEnter, console).
- Inside the span, a reorder that keeps every stream's sends (bytes and frame) in vanilla's order is not a
  difference. A missing or extra send, other bytes, another frame or an in-stream reorder is:
  `conn C join span, stream entity N|main: missing in ours|extra in ours|out of order`. After a passing span the
  connection is compared exactly again.
- **Counter**: the span positions where ours' send isn't vanilla's but the rule passed: report.txt `join span: N
  sends … excused`, report.json `det.join_excused`, the regress line `N join-order excused`.
- Code: `tools/replay/src/det/join_span.rs`.

## Threaded snapshot order

Outside the join the same race runs in every `BasePlayer.SendEntitySnapshots` call: chains whose entities all have a
valid network cache go out from thread-pool batches (`SendSnapshotsAsync`), the rest from the main thread meanwhile
(`SendSnapshotsMain`), and the call returns when both are done. Two vanilla runs of one recording differ there.
- **Flush**: read from vanilla's capture alone. A threaded send is an `Entities` with counter 0xffffffff
  (`SendAsSnapshot(ordered: false)`). The flush is the run of one frame's consecutive `Entities` on a connection, cut to
  its first and last send known to be the flush's: a threaded one, or an ordered one the SnapshotQueue must have held
  (its group entered earlier that frame, the entity older than the frame and sent once in it, the run at most
  `server.updatebatch` long).
- **Still exact**: every send's bytes and frame; everything outside the flush; the ordered sends among themselves; one
  entity's sends; a parent chain among the threaded ones; the order within a batch. Batches can't be read from a
  capture, but each but the last holds over 64 sends (`SnapshotTaskBatchCount`), so no more sends may be mutually
  reversed than the frame had batches: with 65 or fewer threaded sends their own order is exact.
- **Not excused**: an ordered update at the run's edge (`M U U` against `U U M`). It may be the flush's or a send just
  before or after the call, and the capture doesn't say which: vanilla pairs part there too. Also a run with another
  human player's threaded snapshot: occlusion (`OcclusionSendUpdates`) sends those from threads as well.
- A failure reads `conn C threaded snapshots of frame F, stream entity N|main: …` or `… N threaded sends in reversed
  order, K batches`.
- **Counter**, apart from the join's: report.txt `threaded snapshots: N sends … excused: conn C fF N, …` (each flush),
  report.json `det.threaded_excused`, the regress line `N threaded-order excused`.
- Code: `tools/replay/src/det/threaded.rs`, judged by `join_span::judge`.

## Output

Exit 0 when no life diverges (allow-listed differences aside), 1 otherwise, 2 on bad input. Per
life it writes `life<N>-ours.jsonl` (our server's `+rsf.capture`), `life<N>-server.log` (every
`rsf_server` line at debug, unix times) and `life<N>-pins.json` (the server's `+rsf.pins`).
Multi-session runs (botfarm, repro, regress) write report.txt / report.json with `== triage` (PROBES.md § Triage).

## Regression set

Pinned botfarm/repro windows that must not get worse (`data/regress/<name>.toml`; mechanics, ratchet,
accepts, kicks, live animals, cache: replay/REGRESS.md § Regression set).

```
task regress:pin -- <run-dir> <name> [--note T] [--area A]      # pin a window your fix cleared
<bin> regress run <name…> | --quick <area>                      # filtered run; one verdict line per entry
replay regress mine <name>                                       # your checkout's newest run dir
RSF_REGRESS_SERVER='+rsf.trace F' <bin> regress run …            # server args for every entry (part of the cache key)
```

Verdicts: `PASS`, `FAIL` (a ceiling exceeded or an `absent` cause back), `MISSING` (pinned file gone or
changed: re-pin), `ERROR`, `WARN` (live-animal entry without records). Runs land in
`out/regress/<name>/last-<worktree>-<pid>/`; the verdict line ends with yours. `--quick <area>` = that
area's entries plus every `rng_canary` entry (replay/REGRESS.md § Quick tier). A reused outcome ends
`[…s cached]` with no run dir: `--fresh` to get one. Limits: docs/net/FIX-AGENT-BRIEF.md § Locks and waiting. Trailers: replay/MERGING.md § Trailers.

## Checkpoints

```
botfarm repro run <script> --segment 10            # vanilla saves seg-<k>.sav every 10 s in the window
replay regress checkpoint <entry> (--before <secs | #action> [--user U] | --at-firstdiv) [--span S]
tools/retry.sh <entry>@<k> [--watch SPEC] [--no-build]   # build + run + verdict + firstdiv + statediff vs last try
replay regress compare <entry>@<k>                 # its newest run vs the parent's over the same span
```

Replays only the part after a divergence, from the last vanilla checkpoint ≥1 s before it; needs an entry
pinned with segments. What is re-synced and what isn't: replay/CHECKPOINTS.md.

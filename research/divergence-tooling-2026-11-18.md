# Divergence tooling, round 2 (2026-11-18)

Follow-up to research/divergence-tooling.md (2026-11-04). That round's #1 (segments) and #2 (per-site
streams, randlog, randdiff, canaries) shipped. This round asks what still costs agent time, measured on
today's transcripts.

## Evidence

21 transcripts, 23.6 agent-hours: npc41–44, vehicles35–38, events39–41, gatherfarm19–22,
plugins37–39, and the diag agents fix-gatherfarm19/21 and fix-npc43. Scripts:

- `divergence-tooling-2026-11-18-index.py`: lists runs.
- `-calls.py`: tool-call mix and the env switches agents used.
- `-texts.py`: final reports, per-call narratives and where each divergence appears.

Thinking blocks are redacted in the transcripts, so these numbers come from tool calls, results and
final reports.

| measure | value |
|---|---|
| Bash calls | ~4,760; ~2,760 of them are inspection (grep/sed/tail of logs and out/) |
| Inline python (`python3 -c` / heredoc) | 285 calls. Keywords in them: 'frame' 179, report.json 56, tap/probe.jsonl 62, struct.unpack 27, det-spawns 27 |
| One-off analysis scripts written | 6 kill/destroy aligners (events39 destroys/align/kills, events40 killdiff, events41 killmatch/roots/cellorder), 2× groups.py, sg.py, 8 gatherfarm fit/cmp scripts |
| Existing differs used | `replay spawndiff` **0**, randdiff 8 (npc only), statediff 11, regress-bisect 1, npc-firstdiv 1 |
| Temporary instrumentation | 35 tracing lines added to ours, each followed by a rebuild, a re-run and a revert; 20 runs with ad-hoc `RSF_*` switches (RSF_DEEPSEA_NAV, RSF_SCI2_ID, RSF_GF20_FRAC, RSF_DIAG_LEGACY_CLIMATE, …) |
| New vanilla-side code to see one value | 8 C# files: TrainDump, SpawnGroupDump, DeepSeaHeightsDump, CurveOracle, MathIcalls, TodClockTap, InventoryClockTap, a ClockTap extension. Plus 9 hand-written probe tomls, each needing its own vanilla run |
| Recording probe sites in ours | ~110 (`#[port]` 53, `probe::call` 58) vs 3,231 `#[hit]` and 4,462 `/// port:` tags |

### Today's hard divergences: time to localize, and what would have pointed at each

| divergence | agent(s), time | how it was found | tool that points at it directly |
|---|---|---|---|
| Ghost-ship scientists not parented | events39, ~1 h of 2.6 h | Temporary kill trace in ours, then 3 scripts aligning per-frame kill deltas, then a vanilla recapture with kill log, then root-kind tallies | `spawndiff` already reads `parent` and `pos` from both streams but only prints them (`spawndiff/report.rs:36`). Comparing them names the first unparented spawn (#1) |
| Spawn groups never removed (106 vs 104) | vehicles35 found it, npc43 fixed it; ~40 min plus a hand-off | Compared SpawnGroup.Spawn draw frames, counted truth groups, then ran a vanilla probe run (sg-probes.toml) | A registry stream: group register/unregister events per frame on both sides (#1). Or a statics watch on `SpawnHandler.SpawnGroups.Count` (#2) |
| Deep-sea nav terrain sampler (LateSpawn) | events41, ~25 min, plus a new truth dumper | `navgeo-cmp` plus 6 inline geometry scripts, then DeepSeaHeightsDump.cs | Fast already, because a differ existed (navgeo-cmp). The data gap needed a dumper: #6 |
| Crate killed 2.4 ms before the sink message | vehicles37, ~25 min, plus a replay rebuild | Hand-aligned conn timelines in two clocks; the replay inferred group membership from a 1 ms wire rule | Kill records carrying the caller (`site`) in both streams: "vanilla kill under JunkPile.SinkAndDestroy, ours none" (#1) |
| Heli kill-trigger window | vehicles36 → 37 → 38, ~2.5 h over 3 agents | vehicles36 fitted 0.65 s to one replay; vehicles37 measured jitter on its own repro and pinned `IsInterested` enters; vehicles38 fixed 2 regressions the pin caused | Measuring first: a probe with an entity filter and a stack (#4), plus the fitted-constant rule (#7) |
| Critter `HasCloseConnections` read connection entities (no position) | npc43, ~40 min (3 rebuild cycles); npc42 shipped it | Seen only through 5 regress failures. The bug: a query that silently matched nothing | Per-frame critter state (the brain's `woke`/pause flags) diffed against vanilla's (#2). Arming `#[hit]` on the `HasCloseConnections` port would show its return value directly (#4) |
| 1-ulp climate curve form, then loop wrap | gf21 shipped it; it failed the merge wave; fix-gatherfarm21 diag 1.0 h; gf22 0.6 h | Diag bisected pins, then commits, then code paths with a temporary env switch. It recommended reverting a form that was in fact correct. gf22's CurveOracle settled it and found the loop wrap | A generic oracle with differential fuzzing before shipping (#3). Automatic wave attribution (#5) |

Where agents reasoned instead of measuring and were wrong:

- vehicles36's fitted 0.65 s window.
- fix-gatherfarm21's "culprit is the curve". Master's exact rows were luck: they cancelled a TOD error (gf22).
- events39's earlier scores, where two errors cancelled.
- npc24's "vanilla doesn't draw SubFill" (det-rand records nest).
- gf18's fitted InventoryUpdate repeat, removed later.
- The frames-siege/itemphys accept reasons, disproved by the metabolism probe.

Pattern: end-to-end tallies and per-entry scores hide cancelling errors. Only a per-call or per-field
comparison against vanilla settles a question.

## Ranked proposals

Payoff = estimated agent time saved per divergence × how often it comes up. These estimates come from
the cases above; none were measured after a fix.

| # | proposal | candidate | exists | missing | cost | caught today | est. saving |
|---|---|---|---|---|---|---|---|
| 1 | **Lifecycle first-divergence** over the det streams | (a) | spawndiff (uid/spawn/kill, label-aligned), randdiff, InvokeRegLog/InvokeLog, StackProbe (spawn stacks), probe first-differing-call per action | compare `parent`/`pos`/`site` of paired spawns; parent-change, kill-site, group/invoke-registry events on both sides; one `replay firstdiv` that merges every stream by frame and prints the earliest divergence with its caller | 1.5–2 d (the parent/pos compare alone is ~2 h) | ghost ship, spawn groups, 2.4 ms crate, boat kill order (ev40), train ids | 0.5–1 h per lifecycle divergence; several a day across events, npc and vehicles |
| 2 | **Per-frame entity and statics trace on both sides, diffed by statediff** | (c), plus (b) on ours | statediff (save proto, bits/ulps; end of window or segment only), `persist` .sav writer, tap Save hooks, Ser.cs path reader | `+rsf.watch` / `RSF_WATCH` = {ids, prefabs, tags, statics paths, frames}: write chosen entities' `Save()` proto per frame on both sides; `statediff --per-frame` gives the first (frame, entity, field) | 2–3 d | critter y and `woke`, scarecrow 3606 warps (npc41), ghost-ship parent, chicken hunger grid (gf19), group count | Replaces most of the 35 temporary trace edits (one build+run+revert cycle, 5–10 min, each) and the per-frame inline python; ~3–5 agent-h/day |
| 3 | **Generic oracle + differential fuzz** for pure and native fns | (d)+(f) | MathOracle, MortarOracle, PhysicsOracle, DropOracle, CurveOracle (5 bespoke dumpers); rsf-vectors `check::Port` | one truth-only `MethodOracle`: `data/oracles/*.toml` = `fn`, input generator (keys/ranges/edges/random N/from probe.jsonl) → jsonl rows; Rust `oracle!` table mapping `Type.Method` to the port; checked by `task vectors` | 2 d | climate curve form and wrap before the merge wave; also past ones: Rotate sincos, ballista aim, mono double sums | ~2 h + one failed wave per numeric port; ~1 a day |
| 4 | **Probe ergonomics: conditional, stacked, re-armable** | (b) | probes.toml (args/watch/ret), StackProbe for spawns, `repro up` warm vanilla, `#[hit]` on 3,231 fns | `when = {ent, prefab, frames}`; `stack = N` for any fn; `callees = N` (expand via `rsre xref callees`); `#[hit]` records args+ret when armed by a **separate** `+rsf.trace` config (keeps regress probes≠ stable, tooling-handover § Open) | 1.5 d | 3606 (npc41 needed 2 vanilla runs; args forgotten the first time), gf22's step-by-step walk up Heal → MoveTowards → UpdateEstimatedVelocity, heli enters, HasCloseConnections | 1 vanilla round trip (10–15 min) per hunt; ~6 a day |
| 5 | **Automatic wave-failure attribution** | (g) | `regress-bisect.sh` (master first-parent, archived binaries) | merge-wave on fail: run failing entries on master+each pin (reuse agents' archived binaries), bisect inside the guilty pin, attach randdiff/statediff of last good vs first bad | 1 d | b19 (16 veh33 + 6 gf19), b22 gf21 curve, npc43 batch | 0.3–1 h of diag per failed wave, and main stops waiting on diag |
| 6 | **Generic vanilla state query** | (h) | 60 truth dumpers, Ser.cs, probe path reader | `rsf.dumppath <Type.static.path\|tag.path> [frame] [out]` in the truth/tap scenario commands, reusing the probe path reader | 1 d | TrainDump (9 edits), SpawnGroupDump, DeepSeaHeightsDump | 20–40 min per new dumper; ~2 a day |
| 7 | **Process: question → tool table, fitted-constant rule** | (h) | docs spread over REPLAY/PROBES/REPRO | ① one page "question → differ" (lifecycle → spawndiff, draws → randdiff, fields → statediff, nav → navgeo-cmp, NPC pose → npc-firstdiv, report A/B → statemoves/actdiff), linked from CLAUDE.md and the brief template; ② `// fitted:` tag counted by porttags lint, and no merge without a probe behind it; ③ before reverting a fix that worsens a score, check whether the old exactness was luck (#2/#3) | 0.5 d | spawndiff unused while 6 kill scripts were written; heli fit; diag's revert advice | small per case, but it removes whole detours (heli ≈2 h) |
| 8 | Conn-timeline and A/B report subcommands | (h) | statemoves.py, actdiff.py | `replay timeline <dir> --conn N --from/--to` (vanilla tap + ours on one clock, decoded); `replay abdiff <runA> <runB>` per-action rows | 1 d | vehicles38 (53 inline python calls on report.json and conn clocks), vehicles37 crate | 20–30 min per replay-side hunt |
| 9 | Draw provenance | (e) | randlog `at`/`stack`, rand.jsonl sites, census, randdiff | vanilla per-draw stack; make nesting explicit in randdiff output (npc24 misread it) | 0.5 d | none today (vehicles35's draw frames worked) | low now |
| 10 | Bisect over env switches | (g) | — | A generic version isn't worth building: switches are ad hoc code. #2 removes most of the reasons for them | — | — | — |

## 1. Lifecycle first-divergence (`replay firstdiv`)

**Step 0, ~2 h.** In `spawndiff`, compare each paired take's `parent` (through the id map, 0 vs non-0
first) and `pos` (bits, with ulps reported). Today these fields are read (`stream.rs:89`) and only
printed. events39's ghost ship would then have shown up in a line like this (the ids are made up):

`first parent mismatch f<n> scientist2 vanilla <id> on <ghostship id> / ours <id> on 0`

**Then:**

- **Vanilla:** SpawnLog adds `{"ev":"parent","f","id","parent"}` from a `SetParent` postfix. It adds
  `{"ev":"group","f","op":"add|remove","name","pos"}` from SpawnHandler's group list.
- **Kill records:** they get `site` (the StackProbe frames, depth 3).
- **Ours:** `determinism/spawnlog.rs` writes the same events from `set_parent`, the spawn-group
  registry and `kill` (with `#[track_caller]`).
- **`replay firstdiv <vanilla dir> <ours dir>`:** merges spawn, kill, parent, group, invoke-reg, rand
  and probe streams by frame. It prints the first divergence of each stream and the earliest overall,
  with 5 records of context and the caller site.
- **Inputs:** it runs on world-check dirs (det-run and test output) as well as replay dirs.

Example: the 2.4 ms crate would read:

`kill 30299 crate_tools vanilla f… site JunkPile.SinkAndDestroy < … / ours: never`

## 2. Per-frame state trace (`+rsf.watch`, `RSF_WATCH`)

One schema on both sides: the entity's own save protobuf, which statediff already diffs (ulps, id
remap, allow-list).

- **Config (TOML, shared with probes):**
  - `[[watch]] prefab = "rabbit"`, or `ids = [...]`, or `tag = "sci2"`;
  - `frames = "2000-2900"`;
  - `every = 1`;
  - `statics = ["SpawnHandler.Instance.SpawnGroups.Count"]`.
- **Vanilla:** the tap calls `BaseNetworkable.Save(SaveInfo{forDisk=true})` for matches at frame end.
  It writes `watch.bin` as length-prefixed `Entity` messages plus a frame index. Statics go through
  the probe path reader.
- **Ours:** the persist writer serializes the same entities per sim frame to `watch.bin`.
- **`statediff --watch <v> <o>`:** prints the first (frame, entity, field) per entity and the first
  overall. `--around N` prints that field's series on both sides.
- **No rebuild needed.** The ad-hoc env switches and tracing lines become config.

Limit: it covers only what Save writes. Brain-internal state (`woke`, pause) needs its probe-style
watch paths: put a `watch = [...]` member path list on the same entry.

## 3. Generic oracle and differential fuzz

- **Config:** `data/oracles/<area>.toml`:
  - `[[oracle]] fn = "UnityEngine.AnimationCurve.Evaluate"`;
  - `this = "curves:climate.*"` (a truth handle);
  - `inputs = { t = { range = [-1, 25], edges = "keys±3ulp", random = 20000 } }`.
- **Vanilla side:** a truth-only boot (`RSF_TRUTH_ONLY`) evaluates the rows by reflection (Invoke,
  including icalls) and writes `out/oracle/<build>/<fn>.jsonl` with f32 bits.
- **Rust side:** a test binds `oracle!("AnimationCurve.Evaluate", |row| curve::evaluate_loop(..))` and
  reports exact/ulps per input region, plus the worst inputs.
- **CI:** `task vectors` runs it.

gf22's CurveOracle is the template: 9,000 random curves settled the form, and the edge inputs found
the loop wrap that the probed reads (328/329) never reached. gf21 would have had that before its
merge wave.

## 4. Probe ergonomics

- `when = { ent = [..], prefab = "..", frames = "a-b" }` filters at the tap (also lowers caps).
- `stack = 4` appends the managed caller chain (StackProbe's walker).
- `callees = 1` arms the direct callees of `fn` from `rsre xref callees` (unported included). That
  covers gf22's walk up the call chain in one vanilla run instead of three.
- **Ours:** `#[hit]` gains the `#[port]` argument capture behind `+rsf.trace <toml>`, armed separately
  from `+rsf.probes`, so regress numbers don't move. Every one of the 3,231 `#[hit]` fns becomes a
  breakpoint without a rebuild.

## 5. Wave-failure attribution

When `merge-wave` fails, it runs `tools/wave-attrib.sh <wave> <entries>`:

1. Run the failing entries on master plus each pin. Use agents' pushed binaries from `out/bin/<sha>`
   where the tree matches, and build the rest under the build lock.
2. If exactly one pin reproduces, run `regress-bisect` over that pin's commits.
3. Attach `randdiff`/`statediff` of last good vs first bad to the wave report.

Today's 3 diag agents did steps 1–2 by hand (1.9 agent-h). The code-path step (old maths behind an
env switch) stays manual. #3 makes it unnecessary for numeric ports.

## What to build first

Build them in this order:

1. Do #1 step 0 and #7 (half a day together; they remove the most repeated hand work).
2. Then #2.
3. Then #3 and #4, which can go in parallel.

#5, #6 and #8 are each a day, independent of the rest, and good fits for a tooling agent between waves.

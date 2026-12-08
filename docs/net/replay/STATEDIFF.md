# replay — world-state diff and watch
Reference for docs/net/REPLAY.md (read its § Which tool first).

## World-state diff

### Capture (botfarm, `--save-end`: `end_save.rs`, `idmap.rs`)

A window's end state, vanilla's vs ours, as three files:

| File | Written by |
|---|---|
| `s<n>/window.end.sav` (repro: `r<n>/`) | botfarm: after `rsf.mark end-<n>`, `rsf.mark save-end-<n>` then `server.save` (`Handle::save_to`, as `window.sav`) |
| `<out>/ours.end.sav` | replay `--save-end <vanilla's end .sav>`: `rsf_server::persist::write::to_bytes` (the `+rsf.persist` writer) on the lockstep world (`end_save.rs`) |
| `<out>/idmap.json` | the same replay: `{"identity_for_loaded": true, "net": {"<vanilla net id>": ours}, "uid": {"<vanilla item/container uid>": ours}}` (`idmap.rs`) |

- **When ours saves.** At the `--save-mark` marker (default `save-<to-mark>`, i.e. `save-end-<n>`)
  found after the window's start, else at the window's end, else when the replay ends (`how`:
  `mark`/`end-mark`/`replay-end`). On our clock that is `origin + (mark − vanilla origin)`
  (SESSIONS.md § Several sessions); `multi_drive` steps a frame exactly then and writes it once every event
  due at or before that moment has run, and holds the linger open until then.
- **Clocks** (`save_gap.rs`). Vanilla serializes `window.sav` before `start-<n>` (however long
  `server.save` took: 0.02–0.6 s) and its end save ≥ 1 frame after `save-end-<n>`, so
  its timers run longer than the window by both gaps. A window replay therefore boots ours on the
  start save's clocks (`+rsf.clock` = its `harborCrane.time`, vanilla's `Time.time`;
  `+rsf.realclock` = `environment.engineTime`, its realtime) and holds the window shut for the
  measured gap: vanilla's `Time.time` between its two saves minus the marks' span (`preroll`,
  printed as `save gap:`; engineTime when a save has no harbor crane), stepping a frame exactly at
  the opening. With the opening's `Time.time` (pins `frame_origin`) the gap splits: the window
  opens after the start part (load → opening) and the end part (`EndSave::end_gap`, `save-end` →
  the save frame, ~75 ms) runs after the mark, so packets, `tt`-keyed ticks and the save share
  one clock (held whole at the start, every packet ran that much late: turret-flap-s12 0.080 s). At the save it pins `sim::RealTimeSkew` to the end save's realtime − `Time.time`.
  Ours then saves on vanilla's clock to the frame: `harborCrane.time`, `bike.time`, `engineTime`
  equal, loaded `TimeSince`/`TimeUntil` fields one rounding apart (allow-listed at 1 ulp: the
  countdown's start is not saved). Which loaded clocks ours advances: docs/server/PERSISTENCE.md;
  ClockTap's recorded ticks (pins `clock_ticks`) land on this clock by their `Time.time`, so they
  run the measured gap ahead of the packets; per-player frame work (`clocks::frames`: life
  story, TOD) and the relationship queue runs use the pins' clock instead
  (`frames::vanilla_now`, pins `frame_origin`; COMBAT-DAMAGE.md § Flow); a capture without ClockTap
  `relations` pins the queue from vanilla's `UpdateAcquaintancesFor` probe records instead
  (`clock_ticks.relation_probes`, `populate::pinned::clock`; no realtime, so `lastSeenTime` is ours'). The end gap is counted before the window, not after its last
  event. Fields vanilla reads from realtime *while* serializing (`loadingTimeout`,
  `researchTimeLeft`: up to ±100 ms off its `engineTime` snapshot) use each entity's own
  serialization realtime in both saves when the capture has SaveClockTap's `save_rt` records
  (`clocks::save_clock`; ≤ 1 ulp left); older captures keep `engineTime`.
- **Warp** (`warp.rs`). Vanilla's `Time.time` falls behind the wall clock in every frame longer
  than `maximumDeltaTime` (up to several s per ~95 s window), so wall
  spans overstated its game time and the save gap came out negative (clamped to 0): every
  countdown, need tick, spoil and turret tick ran up to the loss too far. With ClockTap records
  (`tt` per frame) every capture stamp — packets, marks, draws, aim/clock ticks, vanilla's probes
  — is moved onto `Time.time` at load (long frames shrink to their game time; anchored at the
  first frame). The realtime skew still steps from the start save's to the end save's at the save
  (evolving it with the warp changed nothing measured). `--warp false` = the raw wall clock; captures without `tt` records are untouched.
- **Ids.** Entities, containers and items loaded from `window.sav` keep their uid in ours (the
  sav loader registers them, `persist/load.rs`, as `Item.Load` does), so the map leaves out
  identity pairs of anything the save held (`identity_for_loaded`); an id it lacks that the save
  held is itself on both sides. Window-created ids: every pairing the replay made while
  rewriting (`remap.rs`; `remote_ids.rs`: an `entid` line's or RPC's target the sender never
  saw, from another member's view), plus, at the end, each member's views swept with the
  same rules (`Remap::paired` on a copy; vanilla's stream fed on to the window's end): own
  player, containers and items by role, other players by userid, `entity.spawn` replies, else
  prefab + nearest position (2 m; 8 m dropped items); corpses (and a kept same id) only with the
  same dead player (`view::corpse_owner`). Members merge first-come; disagreements
  count as `conflicts`. Last, window-created records still unpaired (vanilla networked them to
  no replayed client: repro r21's placed boxes) pair across the two end saves, same prefab within
  2 m, roots first, then children through their paired parent (`from_saves`); first, one dead
  player's unpaired corpses, when both saves hold as many, pair in uid (death) order within 16 m
  (ragdolls drift). When nearest pairing is done, two or more ownerless roots of
  one prefab left on each side, as many on both, pair in uid (spawn) order if the sides' per-axis
  medians lie within 64 m (`Order::Bursts`: a CH47's gibs and fireballs, veh27 r1), so they
  score as pose diffs instead of missing + extra. Then the contents
  of every paired or loaded record (container by index, item by slot + itemid — storage boxes by
  slot alone, as the diff compares crate loot — its held entity and nested container) pair
  across the saves too (`idmap::pair_items`): a corpse's items, unopened crate loot and their
  position-less held entities reached no client. Held entities pair only this way.
- **report.json `end_save`**: `{vanilla, vanilla_exists, ours, idmap, mark, how, vanilla_unix,
  written{ours_unix, entities, bytes, late}, idmap_counts{net, uid, conflicts, from_saves}}`; botfarm copies
  it into `scenario.json` (`replay.end_save`). botfarm keeps the three files only for diverged
  scenarios (`pruned: true` otherwise).

### Diff engine (`statediff/`)

```
replay statediff <vanilla.sav> <ours.sav> [--idmap idmap.json] [--start window.sav]
    [--allow data/statediff-allow.toml] [--json F] [--schema F] [--names F] [--top N|all]
    [--report report.json]   # rewrite that replay report's state + state: triage rows
    [--show <vanilla net id | group>]   # one record's leaves beside its pair's / a group's differing ones;
                                        # unpaired: a vanilla-only id's leaves, a group's vanilla-/ours-only ids
replay statediff <vanilla.sav> --roundtrip [--map F] [--server "+k v …"] [--out DIR]   # identity check
replay statediff --ab <ours run A dir> <ours run B dir> [--allow F] [--top N] [--show …]   # two runs of one entry
```
The `== state` line ends with `N groups, M listed`: only the top 20 groups print by default, so to
compare two runs' group lists, pass `--top all` (or use `--ab`), not two truncated lists.
`--ab` diffs two of ours' runs of one window (regress `last-<pid>` dirs, replay `--out` dirs):
A's `ours.end.sav` takes vanilla's column, B's ours'. Ids go A → vanilla → B through both runs'
`idmap.json` (`IdMap::compose`); ids neither map names (loaded, ours-only) keep their own. Use it
when a change moves an entry's state≠: run the baseline and the new binary on the entry (`regress
run -j 2 <entry>` with each), then `statediff --ab` the two `last-<pid>` dirs. With `--watch` it
pairs two runs' `watch.jsonl` the same way.
`--roundtrip` compares `ours.roundtrip.sav` with `vanilla.loaded.sav`: vanilla's save as vanilla's
own `Load(fromDisk)` leaves it (blocks' Reserved1, demolishable decay entities' Reserved2, players
asleep and not Connected, overdue craft tasks unstarted; `statediff/roundtrip.rs`). Test:
`statediff::tests::a_loaded_window_saved_at_once_is_identical_{s1,s4}` (siege-wire, when pinned).
Exit 0 when nothing differs (allow-listed aside), 1 otherwise, 2 on bad input.

- **Leaves** (`tree.rs`): each record re-encoded and walked off the wire with
  `data/schema/26139947/schema.json`: C# field names (`baseEntity.pos.x`), floats as bits, the
  `NetworkableId`/`ItemId`/`ItemContainerId` wrappers tagged as ids. Repeated messages are indexed
  `[n]`, items by slot `[@slot]`; a present all-default sub-message is a `{}` leaf. Groups strip
  indices (`storageBox.contents.contents[].amount`). Not `persist::compare::flatten`: its Debug
  parse drops tuple-struct ids and collapses list elements onto one path.
- **Pairing** (`ids.rs`): `idmap.json` `net` pairs first; an unmapped vanilla id pairs with
  ours' same id when `identity_for_loaded` (default true) and, with `--start`, the id is in the
  window's start save, and only with the same prefab. Unpaired = `<missing>` (vanilla only) /
  `<extra>` (ours only), grouped by prefab. Vanilla's inner ids (parent, held entity, item and
  container uids, …) go through `net`/`uid` (same fallback) before comparing.
- **Compare** (`diff.rs`): leaf by leaf, floats bit-exact with the ulps distance reported (group
  `max_ulps`); groups by (short prefab name, field path), most frequent first, 3 examples each.
  `totals.differences` = missing + extra + differing fields, allow-listed ones apart (`allowed`).
- **Allow-list** `data/statediff-allow.toml`: `[[allow]] prefab, root?, path, ulps?, reason` (`*` =
  prefix; `root` = the record's root parent's prefab; `ulps` bounds a float entry). Entries only
  from evidence: the uptime clocks (`--roundtrip` boots at 0), the 1-ulp re-based timers (Clocks
  above) and the unobserved deep-sea RHIBs (docs/server/VEHICLES.md § Not ported).
- **In the replay report** (`multi.rs`): when `window.end.sav` lies beside `--save` and the run
  wrote `ours.end.sav` (+ `idmap.json`) into `--out`, report.txt gets `== state` (totals, top 20
  groups), report.json `state` (`{totals, groups, allowed}`), and the triage `state:<prefab>.<path>`
  causes (repro = the whole window; skipped when `--until` cut the window). `regress pin` copies
  `window.end.sav` when present; entries get `max_state_diffs` (`state.totals.differences`),
  ratcheted like the others; absent = not checked, and the first `--update` that measures sets it.

Identity check (`--roundtrip`): pinned windows are at 0 differences beside the two allow-listed
uptime clocks (persist fixes: PERSISTENCE.md § Disk form). Vanilla's own s1 vs s2 saves (same
server, later) differ in positions, flags and time-relative timers that both sides advance over a
window: not normalisation.

## Watch: per-frame entity and statics trace (`+rsf.watch`, `RSF_WATCH`, `statediff --watch`)

Use it to see one value on both sides, frame by frame, without adding a trace line to ours or
writing a one-off vanilla dumper. Off unless a spec is given: one resource lookup per frame (ours).

- **Spec** (one line, both sides; `crates/rsf-server/src/watch/spec.rs`): `;`-separated
  `ids=12668,3606` · `prefab=rabbit,scarecrow` (short names) · `players` · `frames=a-b` ·
  `time=a-b` (`Time.time` s; either end may be empty) · `every=N` · `statics=Type.Member…` ·
  `fields=member.path` (a first segment naming a component type reads off that component). In
  windows `frames` are not comparable across sides (vanilla's `Time.frameCount`, ours' from
  boot): use `time`.
- **Ours**: `+rsf.watch <spec>`, else env `RSF_WATCH` (so `RSF_WATCH=… replay …`, `regress run`,
  `repro run` need no flag). Writes `watch.jsonl` beside `rsf.capture` (the replay's `--out`) at
  the end of each `Sim::step`. Entities: `persist`'s `save` (disk form). Fields and statics come
  from a registry under vanilla's path names (`inventory::submit! { watch::Field | watch::Static }`;
  `rg 'watch::(Field|Static)' crates/rsf-server`). Unregistered names are logged and not written.
- **Vanilla**: `RSF_WATCH=<spec>` in the tap's environment (`repro up`, `tap-run.sh`, det runs;
  `tools/tap/src/WatchTap.cs`). At `ServerMgr.Update`'s end it calls `Save(SaveInfo{forDisk})` +
  `PostSave`, and reads fields/statics with the probe path reader. RandTap drops what the save's
  own hooks write meanwhile. botfarm/repro slice `watch.jsonl` into the window dir.
- **Record** (both sides; tools/replay/src/statediff/watch/load.rs decodes it):
  `{"f":<frame>,"tt":"0x<Time.time f32 bits>","ent":<net id>,"pid":<prefab id>,"save":"<base64 ProtoBuf.Entity>","v":{"<field>":<probe value>}}`
  and `{"f","tt","statics":{"<path>":<probe value>}}`. The records of one frame are consecutive.
  Values are in probe format (PROBES.md § Record). `f` is vanilla's `Time.frameCount`, or its
  det frame under `RSF_DETERMINISM`; ours' `SimTime.frame`. Ours in a replayed window adds
  `"vt"`: vanilla's `Time.time` of the frame (f32 bits, `clocks::frames::vanilla_now`, pins'
  clock), absent while the window is held before its opening.
- **Reading one file**: `replay watch <watch.jsonl | dir> [--ent N,…] [--field P,…] [--static P,…]
  [--all] [--frames a-b] [--t a-b] [--max N] [--bits]` prints one line per record, floats decoded
  (`--bits` adds the hex): `v` fields and statics; `--field` also matches save leaves
  (`baseEntity.pos`), `--all` prints every leaf. `tools/replay/src/decode/`.

```
replay statediff --watch <vanilla watch.jsonl | dir> <ours watch.jsonl | dir> [--by t|vt|frame]
    [--tol 0.05] [--offset N] [--idmap F] [--ab] [--allow F] [--top N] [--json F] [--skip …]
    [--around N | --series all|diff [--max 200]] [--ent <vanilla id>] [--field <path> | --static <path>]
```
- Pairing: `--by t` (default) puts each vanilla frame against ours' last frame at or before its
  `tt`, at most `--tol` s earlier (exact under `+rsf.framegrid 1`). Ours' `tt` is vanilla's
  `Time.time` (`clocks::vanilla::time`), not `SimTime`: from the opening ours' clock runs
  `open − origin + lag` ahead, ~0 since the end gap runs after the mark (§ Clocks; ~70 ms before
  on ai11/ai12, and still in captures without `frame_origin`). Ports comparing restored vanilla
  timestamps with the clock read `clocks::vanilla::time` (Gen2 brains do). `--by vt` does the
  same on ours' `vt` (`clocks::frames::vanilla_now`; held frames never pair; ours without `vt`:
  as `t`). `--by frame` uses ours' frame =
  vanilla's + `--offset` (det runs). Ids go through `--idmap`, defaulting to `idmap.json` beside
  ours' file, then to identity.
- Compared as in § Diff engine: statediff's leaves, ulps and `data/statediff-allow.toml` (root =
  the record's own prefab). Fields (`@path`) and statics count only when both sides recorded them.
- Prints the first differing (frame, entity, field) overall, the first per entity (with the
  frame's other differing paths), a per-field summary (frames differing, max ulps, first), and
  per static its first differing frame and how many differ. Exit 0 = equal, 1 = differs, 2 = bad
  input.
- **Series** (`watch/series.rs`): one value per paired frame on both sides, `!` on unequal ones,
  headed by `N of M paired frames differ, first f… last f…`. Target: `--static <path>` (with or
  without `@`), else `--ent` (default: the first differing entity) + `--field` (default: its first
  differing path; any leaf, e.g. `baseEntity.pos.y` or `@FSMComponent.CurrentState.Name`). Range:
  `--around N` (±N paired frames of the first difference), `--series all` (every paired frame) or
  `--series diff` (only differing frames); at most `--max` (200) lines, the rest counted.
- **Ours-only fields** show in a series but are never diffed (vanilla has none): `rsf.pinned` =
  which replay pins drive the entity (`puppet` animal/NPC poses, `track` recorded rigid-body
  poses, `updates`/`stationary` a vehicle's recorded UpdateClients/Reserved7; empty = ours' own
  sim; `watch/pinned.rs`). Add `fields=rsf.pinned` before blaming a port for a puppet's value.
- `SpawnHandler.Instance.SpawnGroups.Count` (`spawn_group::tick::spawn_handler_count`) = registered
  groups + IndividualSpawners, as vanilla's list.
- Gotchas: vanilla samples mid-frame (after ServerMgr.Update; ours at step end), so a field
  written later in vanilla's frame shows one frame late. Expect `±1` frames before you suspect a
  port. Save may call probed functions, which adds probe records to a watch-on capture.

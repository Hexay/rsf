# replay — several sessions and frame grid

Reference for docs/net/REPLAY.md (read its § Which tool first).

## Several sessions, marker windows (botfarm)

```
cargo run -p replay -- <tap.jsonl> --fast --session all|<conn,#N,…> [--from-mark L] [--to-mark L]
    [--save <window's .sav>] [--server "+moderatorid <id> …"] [--server-log F] [--out DIR]
```
`--session all` (or a list), or any marker flag, replays every selected connection into ONE
lockstep sim (`multi.rs`, `multi_drive.rs`; lockstep only), each as its own connection
(ours: 1, 2, … in the order of their first FinishLoading), and writes `report.txt`,
`report.json`, `ours.jsonl`, `server.log`, `pins.json`. The single-session path above is
unchanged (the gate's).

- **Members** (`group.rs`): each session's cut of the window — from its first FinishLoading in
  it (or the window's start, for one in game then: *preconnected*) to its last packet or the
  window's end. A session that ends earlier sends its disconnect at vanilla's time, so the others
  see it become a sleeper.
- **One clock.** The lead (first FinishLoading) joins at 0 and its FinishLoading is the origin;
  later joiners connect so their Ready lands at vanilla's offset from the lead's (from the start
  of the frame that handled it, `plan::ready_frame`, plus the 1 ms packet delay: the life story
  counts from that frame), and every life
  packet goes out at `origin + (vanilla t − vanilla origin)`, never before its own FinishLoading.
  For a window the origin is the moment every preconnected member has rejoined (their join
  packets back to back): the server's pins clock is held until then (`hold_clock`,
  `populate::pinned::start_clock`) and the members vanilla had awake are woken (`end_sleeping`).
- **One step per vanilla frame.** Vanilla drains every queued message at the start of a frame
  (`ServerMgr.Update` → `Net.sv.Cycle` → `ProcessRead`) and handles them all at that frame's
  `Time.time`. Captures since fix-frames stamp each client packet with its frame (`f`, `tt`;
  docs/net/TAP.md); `rsf_net::tap::group_frames` gives every packet of a frame the first one's
  time (`Pkt::frame_t`: the frame's own `tt` on the warped clock, `Warp::frame_start` — the
  wall-clock warp put a long frame's packets up to 24 ms off it, a frame before or after
  `clocks::frames`' life-story frames), so `client::queue` makes them due together and they
  reach one sim step, members tied on a due time in vanilla's arrival order. A junk tick and its
  correction 0.1 ms later then cancel in one `FinalizeTick`, as vanilla's (social2-poi-s38's
  x=1e30 tick: 192 → 125 differ). Once the window's frame grid exists (§ Frame grid; placing-only too),
  a stamped life packet (on the stepping grid, a `frames.rs`-derived one too: its warped arrival
  trails its frame's `Time.time` by ms, so it went a frame late; inv4-droplos-s21 #44's container
  temperature was one frame of TOD on) is due no later than its frame's grid time (`multi_drive` `Seat::due`,
  `Pkt::frame_stamped`): the f32 `tt` misses the grid's f64 frame time by up to an ulp either way,
  and on the free clock a step reaching the frame could run its admission flush first (coverage
  r14: the heli mount RPC landed 23 µs after its frame's update, which then sent the heli a frame
  late). Early ones keep their time: snapping them too was 5 worse / 9 better on the full set; the
  worse ones read were free-clock re-phasing (`Sim::next_deadline` counts from the last step).
  Older captures take their frames from ClockTap's records
  (`frames.rs`, its rules and their basis in vanilla; `--frames false` turns it off): between two
  frames' food spoiling / livestock needs records with a job in common, the packets are the later
  frame's; elsewhere the older gap rule. Checked against the stamps of all stamped captures: the
  only packet placed wrong was in a frame whose `ServerMgr.Update` threw.
  Captures without records keep per-packet times: a fixed sub-ms gap is not vanilla's frame
  boundary (`git log --grep coalesc`). Ours stamps one frame's responses alike, so probes'
  user-less records (`probes::slot_of`) break a tie between members' windows by vanilla's later
  action, as vanilla's side does.
- **Window from a save** (`marks.rs`): `--from-mark` opens at the first marker with that label
  (`rsf_net::tap::parse_line` → `Line::Mark`), `--to-mark` closes at the first one after.
  `--save` is the `.sav` the orchestrator copied right before the start marker: preconnected
  players come back from it as sleepers (`SpawnPlayerSleeping`), and the runtime-world pins only
  add what the save lacks. A preconnected player missing from the save is flagged in the report
  (it joins as a new one). Such a save is a running server's state, so the pins carry
  `live_save`: held entities keep their saved holster/hand visibility instead of vanilla's
  `PostServerLoad` hiding them (vanilla never reloaded), and sleepers' modifiers count as sent,
  except for the users in `modifiers_unsent_users` (`modifier_sends.rs`: vanilla sent
  `UpdateModifiers` within 1 s of their first FinishLoading, i.e. it booted since they last
  played). A botfarm segment (`--segment`,
  docs/net/BOTFARM-RUN.md § Segments) is the same shape mid-window: `--from-mark seg-<n>-<k>
  --to-mark segend-<n>-<k+1> --save seg-<k>.sav --save-end seg-<k+1>.sav --save-mark
  segend-<n>-<k+1>`; the pins (draws included) are cut to the window, so no trimming is needed.
- **Pins** (`multi_pins.rs`): what vanilla rolled for everyone — world, gone, spots, launches,
  fireballs, lookups, despawns, impacts, merges, bodies, fixed grid, animal tracks and the `draws` — is
  read once off the whole capture (`session::global`: every line, each send once) on the pins'
  clock. Per member, moved onto it and merged in vanilla's order: gives, consumes, the bites it
  took (`userid`), its InventoryUpdate runs (`inventory_ticks_by_user`) and each `RespawnAt`
  (`spawns`, per userid, in place of `rsf.spawnpoint`; a rejoin into a sleeper or a dead life has
  none) and each fresh join's created point (`new_players`: its first own snapshot after the Ready
  when dead, `plan::new_player_point`; RespawnAt's `SetParent(null)` re-groups there before the
  spawn). What the window's save cannot carry (`saved.rs`): `previous_lives`, the users whose first
  member in the window has a dead life (later dead rejoins follow our own deaths; vanilla's `UserPersistence` had their last life story: their new player waits dead,
  rsf_server::combat::persistence) with `previous_life_stories`, that story as the member's first
  `OnRespawnInformation` showed it (proto hex), and `saved_despawns`, each saved `generic_world`,
  `player_corpse`, `item_drop_backpack` or `item_drop` vanilla destroyed in the window with no
  client RPC on it (its despawn timer, armed before the save and not in it, ran out): the server
  re-arms its `IdleDestroy` / removal for that time when the pins' clock starts; and
  `window_closes`, a saved construction seen losing its demolish (0x100) or rotate (0x80) flag
  (the unsaved 600 s `Invoke`): the server, which keeps a live save's open windows, closes it
  then (`building::block::arm_window_closes`); unseen ones stay open.
- **Per-connection diff.** Each member is diffed with `align::life_report` against vanilla's
  replies to that connection: its own lines plus multi-recipient lines listing it (`conns`,
  docs/design/BOTFARM.md); a capture without recipient lists attributes every such line in the
  member's time span to it (`Shared::All`). Other players map by userid (`remap.rs`), so actions
  on another bot and what it sees of them (`(other)` keys) compare. `--server-log` gives are
  matched per member.
- **report.json**: `{mode:"multi", window{start,end,from_mark,to_mark,origin,ours_origin},
  totals{connections,actions,differ,unmapped,kicked}, connections:[{conn,userid,start,ours_conn,
  preconnected,first_divergence,first_cause,report}], causes:[{kind,target,reason,count,actions}]}`.
  `report` is the life report above (per-action `vanilla`/`ours`/`missing`/`extra`/`log`, now
  with the target's vanilla id). `start` = the session's unix start: an action happened at
  `start + report.window[0] + vanilla_t` on the tap clock. A cause (`causes.rs`) groups differing actions by `<action>
  missing|extra <first key's message kind>`, the target's prefab (`player` for players) and our
  first `rsf_server::validate` line in the window that is not a hurt line (`player hurt`, `metabolism
  hurt`: in almost every window), digits masked; most frequent first.
- **upstream**: an action with no such line gets one (`upstream.rs`; per action and per cause, not in
  regress cause keys), first that applies: its own RPC or console command has no handler in ours
  (the server's "has no M1 handler" / "not handled" line); the life's first divergence, when it has a
  reason and comes no later (`after the first divergence: <reason>`); else the first differing
  key's message followed to the other side — its entity never networked there, the same message
  sent earlier/later (bucketed), or never sent. RPCs and console commands carry their send sites
  `[vanilla: Type::Method,…; ours: file,…]` from `data/replay-send-sites.tsv` (`tools/send-sites.sh`
  regenerates it from the reports' causes; `-`: no string literal of the name there).

A preconnected player missing from the window's save (e.g. the default save) rejoins as a new
player and differs on its missing inventory.

## Heartbeat phase (`tools/replay/src/heartbeat.rs`)

Used-up items leave their container at `ServerMgr.DoHeartbeat`, every 1 s from the server's start, so
the phase decides which side of a player's action the removal falls on. The replay pins vanilla's
(`clock_ticks.heartbeat`; the server follows it once the window opens, `rsf_server::sim::heartbeat`):
- first from `ServerMgr.DoHeartbeat` or `ItemManager.Heartbeat` lines in `probe.jsonl`. Each says a beat
  fell due after the frame of the clock record before it and by the start of the next record's (else, by its
  own time, between the frame before and its own); all of them must share one phase;
- a single line pins too, logged as `1 line, not cross-checked`;
- else from vanilla's messages (`heartbeat/resends.rs`): the beat marks the container of a used-up item dirty again, so
  the player's next inventory tick (0.1 s) sends the same contents a second time. Counted when the send before it had
  lost an item and no command of the player came in between; the beat fell due by the start of the send's frame (its `stt`), not by
  the send, which a long frame can put 85 ms later, and after the player's recorded inventory run before it (without one: 0.1 s
  before the frame ahead of the send). Two or more must share one phase. One alone pins nothing: other
  things mark a container dirty too. `replay heartbeat` prints both phases, so the probed recordings check the rule;
- one line off the others' phase, neither source, or no clock records: ours' own phase stays. Such a recording
  can differ where an action follows a used-up item within a second: a limit of the replay, not a
  server fault. To settle one, record again with an `ItemManager.Heartbeat` probe.
Every run logs what the phase rests on (`heartbeat: …`); `replay heartbeat <tap.jsonl>…` prints the same per
recording without a run.

## Inventory runs (`tools/replay/src/inventory_runs.rs`)

A changed container goes out at its player's next `BasePlayer.InventoryUpdate`, whose repeat is a draw per
wake (`0.1 × Random.Range(0.99, 1.01)`). ClockTap records the runs (`clock_ticks.inventory`). A capture from
before that tap gets them from its probe lines:
- `BasePlayer.EndSleeping` starts the invoke, `PlayerInventory.ServerUpdate` with delta 0.1 is a run. The run's
  line often names no player;
- each wake takes the repeat whose runs, by `InvokeHandlerBase.DoTick` over the recorded frames, all have a
  line, for as long as they do. The longest chain goes first and takes its lines away;
- it ends at the player's next `StartSleeping` (it cancels the invoke) or `OnDied` line (a dead player's run
  writes no line), so another player's lines on nearly the same grid are not taken for its own;
- every line must belong to a wake, else nothing is pinned and the log says how many are left over.

## Order within a frame

Vanilla's frame: FixedUpdate, then Unity's own timers (`ServerMgr` starts `DoHeartbeat` by name, so it is one),
then `ServerMgr.Update` with the packets (`Net.sv.Cycle`), then `InvokeHandlerBase.LateUpdate` with every
`InvokeRepeating(Action)`, `InventoryUpdate` among them, in its list's order. A step of ours keeps it:
- the beat goes before the step's packets, never before those of a step that starts ahead of it. Only a step
  that is a recorded frame (the grid's, a run's) takes one within that `Time.time`'s f32 rounding (`Heartbeat::due`);
- a recorded run goes when vanilla ran it, plus `frame_lag` as the packets (`ClockPins::run_due`), so after all its
  frame's packets; on the frame grid in its frame's step, or its last packet's;
- on the free clock it has a step of its own there (`inventory_tick::next_due`, `Sim::run_step`), which runs nothing else: what
  fell due since the frame's start (an invoke, a player's update, the beat) waits for the next frame. What it sends reads the clock
  of its frame, not of the step (the containers' temperature: `tod::hour_in_frame`). The free frames after it keep their places (`Sim::free_from`). A
  run no step took goes before the next step's packets (`run_overdue`);
- a pinned vehicle's recorded `UpdateClients` run goes in the step it falls due by, after the packets; one vanilla sent before
  the step's packets goes ahead of them (`track_pins::run_before_messages`).
Runs of several players in one frame follow ours' subscriber order, not vanilla's list (TODO(exact)).

## Frame grid (`+rsf.framegrid 1`, `clocks/grid.rs`; opt-in)

Ours' free clock steps 240 fps from the *previous* step plus every packet, pin and timer
deadline, so adding or dropping one step re-phases every later frame (fix-ai9: dropping pin
deadlines moved 48 entries). With the grid, once a window opens and while the capture's
SaveClockTap frame records last (`clock_ticks.frames`/`frame_runs`: entries with `save_rt`;
the rest keep the free clock), the sim steps only on vanilla's frames
(`open + Time.time − frame_origin + frame_lag`, the packets' clock) at vanilla's `deltaTime`:
- packets arrive on their frame (± `REACH` 0.5 ms; stamped and derived frames line up);
  ours' timers, fixed-rate schedules and weapon events run in the first frame after they fall due;
- pinned terrain checks (`clocks::terrain_check_due`) run on their ClockTap record's frame (`tt`,
  `terrain_frames`): a wall stamp at a frame's start fell on either side of its step (gf41);
- pinned animal events (`puppet::frame`) run in the frame their stamp falls in
  (`grid::due_in_frame`), as do member disconnects (their stamp is vanilla's last send, inside
  the frame that dropped them: `multi_drive` snaps them back to it);
- a joining member's handshake replies (ours' client, not vanilla's) step on arrival, else each
  round trip waits a frame (0.125 s at the save hitch). Such a split step is no vanilla frame:
  it runs only the handshake (`Sim::split_step`), and the next frame keeps its recorded dt.
  Split steps log `grid: split step`; none may land on a vanilla frame;
- the end save keeps its exact step, on vanilla's save frame + `frame_lag` (STATEDIFF.md § Clocks, end gap);
- each frame steps at its own `Time.time` (`clock_ticks.frame_tts`, replay `frame_times.rs`).
  Gap: `realtimeSinceStartup` stays `Time.time` + skew. Vanilla reads it live (inv4-partialname-s28: two
  joins 2.9967 s apart in `Time.time`, 3.015 s in realtime, decide the mission queue's 3 s cooldown), but
  its reads (e.g. TeamUpdate's `teamLifetime`) come 0.3-3.7 ms after every ClockTap record of their frame,
  so no same-or-earlier record gives it within 0.4 ms; a first-record lead moved sends both ways.
Why it is the goal: the free clock's frames are packet-driven, so frame-count rules land on ours'
4.17 ms frames, not vanilla's (deaths-npchits-s14: `NetworkPositionTick`'s six-send tail after a
mortar stops, 22 ms vs vanilla's 37 ms, decides a group invoke's reschedule; grid 51 → 32 differ).
Without the opt-in the recorded frames still hold the hurt triggers' 1 Hz ticks
(`vehicle::hurt::ticks`) off a free step strictly between two vanilla frames at most one free
step apart (`grid::between_frames`): vanilla ran that invoke in the later frame, after its
packets (deaths4-sleeperwound-s23: the kick at 388.3116 before the hurt due 388.3115). Moving
whole free steps onto the packet's frame instead was tried (gatherfarm29): it reordered sends
from the first second in inv5-beartrap-s31 (66→132 differ) and deaths-woundroll-s15's ballista
dts (27→345 probes≠). Hitch frames are left alone: ours' timers landing just after one's start
would move a whole hitch late (frames-siege-r2's respawn update: 37 ms).
Each frame's `realtimeSinceStartup` and the subscription passes' reads are recorded too, not
pinned yet (TAP-CLOCKS.md § Clocks, `frames` `rt`/`drts` and `subs`).
Regress: `frame_grid = true` under `[replay]`, or `RSF_REGRESS_FRAME_GRID=1` for a trial on all.
Gotcha: the grid renumbers frames by design: never byte-compare a grid run with a default one.
Which entries use it: per-entry `frame_grid`; `grep -l 'frame_grid = true' data/regress`.
A bot's leave lands on the frame that read its DisconnectReason (`group::Member::leave_frame`).
Default once the worse causes are fixed.

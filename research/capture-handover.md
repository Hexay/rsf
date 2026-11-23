# Capture handover (round 7, fix-tapframes)

Worktree /srv/agents/work/rf-tapframes (removed after landing), branch fix-tapframes. Vanilla clone
/srv/agents/work/rust-builds/26139947-tapframes (k=25, port 29600) was removed at the end. Repro state is
in out/botfarm/tapframes/ and out/botfarm/tapframes-loot/, logs and run copies are in out/tapframes/, and
the tap build is out/tapframes/tap-bin (TAP_BIN). The scratchpad scripts were not kept. They were thin
wrappers: `tools/botfarm repro up --server-dir <clone> --port 29600`, then `run <script> --bots 3`, then `down`.

## 1. Server-send frame (`sf`/`stt`)

- Tap (tools/tap/src/TapMod.cs, TapWriter.cs):
  - Prefixes on `NetWrite.Send(SendInfo)` and `SendImmediate(SendInfo)` stamp `frameCount` and
    `Time.time` bits per pooled NetWrite (a reference-keyed map; ProcessWrite pops it).
  - Prefixes on the static `BasePlayer.SendEntityUpdates`, `SendEntitySnapshots` and
    `OcclusionSendUpdates` refresh the main thread's frame. A send from a pool thread (cached
    snapshots, `ordered: false`) takes that frame, because those passes wait for their tasks inside
    the frame: BasePlayer.cs:4955, :5218 and :14528 call `ThreadUtils.WaitForTasks`, which spins the
    main thread (Facepunch.UnityEngine ThreadUtils.cs:15-38). The commit message of 71a8471b4 quotes the lines.
  - They are separate keys from `f`/`tt`, because capdiff's `frame_t` and client::queue read `f` as a
    client frame on any line. Old taps have no `sf` and read as before (docs/net/TAP.md).
- Reader: `rsf_net::tap::SendFrame` (`Record::send`), capdiff `Pkt::send_time`, replay
  `animals::Step::tt` (snapshot steps only), rsf-server `animal::pins::Step::tt`.
- Puppet (`crates/rsf-server/src/animal/puppet.rs::pin_to_frames`):
  - It runs once, at the first frame. Each step with `tt` that lands on the grid
    (`FrameGrid::at_time`, within REACH) is moved to that frame.
  - The puppet's events are then stable re-sorted by time, because `next_due`/`frame` need time order.
    They are byte-identical to master.
  - The `puppet frames:` log line counts the framed steps and the re-sorted ones.
  - There is no clamp. Steps off the grid and untimed events (bites, eggs, leaves, regroups, RPCs) keep
    their stamps.
- Dropped: d2643c72a's per-event `due` inside `next_due`. It let a framed step fall due ahead of
  untimed events queued before it, so `Sim::next_deadline` returned a past deadline and the replay hung
  (familiarity window, r4). fix-det-wobble owns the next_deadline guard and got that repro.

### Results (snapcount L1, base master 2b9100653 vs head 71a8471b4)

| entry | base | head | re-sorted / framed |
|---|---|---|---|
| frames-herd-r9 | 18 | 23 | 1 / 1213 |
| frames-animals-r10 | 28 | 26 | 6 / 8767 |
| frames-hunt-r11 | 87 | 69 | 18 / 2150 |
| frames-familiar-r12 | 26 | 26 | 2 / 1845 |
| total | 159 | 144 | |

- Why herd-r9 got worse:
  - Vanilla sends one extra ordered copy, and it is gone.
  - But the pinned delivery now lands in the same frame as ours' SnapshotQueue send of the queued pose.
  - Ours sends that one unordered; vanilla sends it ordered.
  - This is a divergence in ours' server. The late stamp used to hide it. It is next for whoever owns
    animal snapshot send order.
- Round-8 server item (ours' snapshot send order), frames-herd-r9:
  - Entities: stags 26549–26552 (vanilla uids), about 56.72 s after the window origin.
  - Vanilla sends each of them one ordered `Entities` per connection: conn#0 (…956653) at 56.724,
    the others at 56.728 and 56.734.
  - Ours sends conn#0 a single unordered one at 56.746. On the other two connections it sends an
    unordered copy plus an ordered one (56.729/56.729 and 56.735/56.738).
  - So ours' queued-pose SnapshotQueue send goes unordered where vanilla's goes ordered.
  - Repro: `snapcount.py out/regress/frames-herd-r9 <run> --ent 26549`.
- The master binary FAILs state≠ by 1–2 on the new entries, as expected: they were pinned with head.
- snapcount.py is at b1a660456 (not on master): `python3 snapcount.py <vanilla tap> <ours run dir>`.

### Byte A/B (tools/ab-bytes.sh, commit-built binaries)

AB_RESULT

## 2. clocks3-loot-s30 window closes

- Probes: data/probes-windows.toml (`DecayEntity.StopBeingDemolishable`,
  `BuildingBlock.StopBeingRotatable`). tools/replay decay_ticks.rs turns them into the clock pins
  `demolish_stop`/`rotate_stop`, and `block::arm_window_closes` skips the stream closes that they cover.
- Botfarm `reach`, 3 bots, out/botfarm/tapframes-loot:
  - s7 → clocks3-loot-w7: 3 StopBeingDemolishable invokes (24956, 27682, 29215), all clock pins. The
    stream inferred no window_closes.
  - s8 → clocks3-loot-w8: 1 invoke (31460) and 1 loot countdown.
  - s10 failed its setup (RCON handshake). Vanilla restarted 3 times over the runs.
- StopBeingRotatable fired 0 times. A rotate window needs a rotate inside 600 s of placement, and the
  s7 tap has no `DoRotation`.
- Uid 32037's close in s30 stays stream-inferred. The new entries are the vanilla-invoke references
  beside it, and s30 was not retired.
- Pins: w7 58/450 differ, 196 state≠, 45 causes. w8 77/395 differ, 306 state≠, 64 causes.
  Both are at capture.

## 3. The -r3 hurt-draw shortfall (explained)

- Reproduced on fresh-boot try 2 (out/botfarm/tapframes/r14 → livestock-hurtdraw-r14).
  - Rally was -258,440, the probes were data/probes-hurt.toml, and 0/17 differ, 20 state≠ at capture.
  - Wolves 26441 and 26442 each bit cow 12639 once. That gave 2 `BaseCombatEntity.Hurt` and
    2 `SenseComponent.Hurt`, but 0 draws.
  - Both times `IsSoreAt` was false, `RefusesToTarget` true and `CanTarget` false.
- Vanilla path:
  1. `LivestockAnimal.Hurt` → `base.Hurt` → `BaseNPC2.Hurt` (NoteAttacker) → `BaseCombatEntity.Hurt` →
     component `SenseComponent.Hurt`.
  2. `SenseComponent.Hurt` draws only when `CanTarget(initiator)`, and `CanTarget` checks
     `Observer.RefusesToTarget(entity)`.
  3. For a LivestockAnimal and a non-player, that is `!IsSoreAt(entity)`.
  4. `RememberAggressor` runs after `base.Hurt` (LivestockAnimal.cs:4399).
  5. So a predator's first bite, when the animal holds no grudge and no herd-distress attacker, draws nothing.
     Later bites draw.
- The older data fits this: npcspawn r7 cow 12640 took 3 hits and 2 draws, and its first hit was
  undrawn. The earlier note "every hit drew" was wrong for 12640.
- Impact on ours:
  - Ours' replay `rand_bites.rs` infers bites only from `SenseComponent.Hurt` draws, so it misses
    exactly these first bites.
  - The rsf-ai port of `refuses_to_target` is in `livestock/defence.rs`.
  - Fixed in tools/replay/src/silent_bites.rs (rule in its module doc). An attack on livestock that
    runs to its `DoDamage` invoke (State_Attack: Delay 0.5 + `AI.defaultInterpolationDelay` 0.1;
    State_AnimalBite: bear 0.5302) hits on the first frame whose Time.time reaches entry + delay.
    An undrawn hit landed only if the victim wasn't sore at the biter: one remembered aggressor, kept
    for `Livestock.grudgeDuration` 45 s.
  - Checked against HitInfo.Init with the probes ignored: herd2-savepose-r4 3/3 and
    livestock-hurtdraw-r14 2/2, same pair and frame, 0 extra.
    - livestock-herd-r4's bites are on Gen2 victims, which all drew (8/8).
    - Older captures (combat-bites-s4, combat2-eats-s18) have no `gen2_state` clocks.
    - Without soreness, herd2-savepose-r3 over-bit a fleeing sheep 3×.
  - Result: livestock-herd-r3 state≠ 24→22 (2 cow health), herd2-savepose-r3 23→22 (sheep health).
  - Still unmodelled: herd-distress soreness, and a missed first bite before a silent one.

## 4. Train spline identity (for round 8)

- Problem, from fix-wire-vehicles: train vectors could not name the spline. A `TrainTrackSpline` (a
  scene component with no net id or host) fell through `ProbeValue.Append` to null, both as `this` and
  as `ref frontTS`.
- Change: such a value now records `{"spline": "<path>"}` (tools/tap/src/SplineRef.cs). `<path>` is
  byte-for-byte truth trains.json's `path` (`Spline::path` in rsf-server truth/trains.rs). Only
  probes that record splines change, and no regress entry probes them.
- Round 8 needs:
  - A tap rebuild, then a recapture of the train vectors (data/vector-probes/{trains,server/veh-trains}.toml).
    `this` shows up only when a probe's `args` names it.
  - On the reader side, map `spline` to the truth spline index by its path.
  - This was compile-checked only. No train capture was run here.

## Files read

- Vanilla: BasePlayer.cs (send passes and waits), ThreadUtils.cs, NetWrite (Send, SendImmediate),
  LivestockAnimal.cs (Hurt, RefusesToTarget, IsSoreAt), SenseComponent.cs (Hurt, CanTarget),
  DecayEntity.cs and BuildingBlock.cs (StopBeing*).
- Ours: crates/rsf-net/src/tap.rs, tools/capdiff/src/session.rs, tools/replay/src/{animals,decay_ticks,
  saved,rand_bites}.rs, crates/rsf-server/src/animal/{pins,puppet}.rs, crates/rsf-server/src/clocks/grid.rs,
  crates/rsf-server/src/building/block.rs.

# Handover: fix-metabpin line (metabpin, metabstart, splitflush, todphase)

Worktree /srv/agents/work/rf-metabpin. Scripts: out/metabpin/scripts/ (`python3 <script>`, cwd
/srv/agents/work/rustframework). Landed: fix-metabpin (a), fix-metabstart, fix-splitflush (b).

## (a) Metabolism tick cadence from UpdateMetabolism sends (landed)
- Unprobed users get `metabolism_rpc_ticks_by_user` (tools/replay/src/metab_cadence.rs): owner sends chained
  at 2.125 s (or 4.25 s over a silent tick), t = send − 0.2 ms, delta 1.0625. metabolism/pins.rs
  `pinned_tick` suppresses the own count only `RPC_HOLD` before a pinned tick.
- Hold-out (holdout.py): precision 97.7%, recall 91.3%. Full A/B out/metabpin/full2: 20 better, 0 worse.

## Window-start full snapshot (fix-metabstart, landed)
- `metabolism_sent_users`: when vanilla's first in-window owner send is a delta, EnterGame's
  `metabolism::pins::take_sent` clears needs_full/dirty and seeds the mask baselines (out/metabpin/full3).

## (b) Split-frame double flush (fix-splitflush, landed)
- `Subscriber.flushed` records each flush; a puppet step within `FLUSH_SPREAD` (4 ms) of a flush that sent
  the entity only poses. Full A/B out/metabpin/full4: dups 5617 → 3885 (vanilla 1993), regress lines
  identical; 6 entries 1–5 sends farther (ai11-critters, ai6-roam, mutate-r3, rocket-spawn-ground,
  io-devices-s10, clocks4-playerclocks-s2).
- TODO(exact): the 4 ms window is a heuristic. Exact: ours' puppet steps in vanilla's frame.

## (c) IO child createdThisFrame (diagnosed, no fix)
- scripts/iomiss.py lists the misses (35 = 12 entries × one IO child, every conn); scripts/around.py shows a
  conn's messages around a uid's first send.
- Queuing is ported right (groups.rs `switch_group_then` → `queue_for`). siege-wire-s4 debug: ours admits
  conn 5 at sim 564.0809 (empty), spawns at 564.0823, sends at 564.2048; vanilla admitted in the spawn
  frame after the console command. Phase grid admission one frame early.
- Send-burst pin ruled out (scripts/burstpin.py over out/subs2/grid/hold/*: 5223/28357 admissions send).
- TODO(exact): same frame-placement gap as (b).

## ToD phase from probed inventory temperature steps (fix-todphase)
- `tod_phase::by_frames` took the lowest phase the networked dateTime samples allow (1/30 s resolution,
  e.g. 155/256 agree). `clock_ticks.tod_steps` (tools/replay clock_ticks/tod.rs): vanilla's
  `PlayerInventory.UpdateContainer` type-0 temperature moves in whole ToD steps; one player's consecutive
  ticks (0.08–0.12 s apart, unique near-temperature match) give a step count; `narrow_by_steps` keeps the
  dateTime-agreeing phases whose clock steps match the most pairs. Log: both ranges, or "no probed steps".
- Full A/B out/metabpin/full5 (A = da79932a0, B = c8f7216fc) + full5b (bagpose rerun): 76 DIFF; regress
  lines 28 better, 10 worse (accepted). State≠ totals: dateTime 15 → 0, metabolism temperature 48 → 12,
  inventory temperature (×3 containers) 226 → 235. Per entry: out/metabpin/full5-invtemp.txt
  (`git show 1f875a443:research/metabpin-invtemp.txt`). Cleared accepts dropped: deaths4-corpseorder-s8, metab-lifestory-s3.
  antihack3-vineterrain-s32 has no frames (head-start path), unchanged.
- Tried, rejected: sample frame shift −1/+1/+2, inventory hour before the frame's step (RSF_INVEARLY):
  none better on all (out/metabpin/todx.log, todshift*.log).

## Last-tick hour read (player 22723 class): diagnosed, no fix
- Deciding fn: PlayerInventory.ServerUpdate → BaseEntity.currentTemperature → Climate.GetTemperature
  reads TOD_Sky.Cycle.Hour directly. Probe capture out/botfarm/metabpin/r1 (probes-tod.toml): in each
  frame TOD_Time.Update runs before BasePlayer.InventoryUpdate, so ours' late_hour is the right read.
- r1 replayed: no player-container temperature diffs, both with the recorded tod_frac and with it hidden
  (narrowing pins 0.017708 vs exact 0.0177234, same grid phase; 207/207 steps agree).
- corpse-gather-s1 (RSF_DBGT): live clock == save-path clock at every tick (dateTime 0 diffs). Per tick
  ours − vanilla is 0 on ~2/3, ±1 step on the rest, both signs (out/metabpin/scripts/invlevel.py); the
  end state just samples the last tick. Not a level offset.
- Cause: all 11 entries (10 accepts + metab-lifestory-s3) have no ClockTap `inventory` records (r1 has
  3068), so each run's frame comes from nearest_tick over send times; a ToD step between that frame and
  vanilla's gives ±1 step. Their probes carry no player (ent null), so runs can't be pinned per user.
- Exact fix = re-capture with ClockTap inventory runs; no code change.

## Life story stats + monument/swimming time (fix-lifestats)
- Lifestory state≠: 2613/2920 sit in no-frame entries (timing, scripts/lifeframes.py); the real gaps
  were missing writers. Sites from `task rsre -- xref 26139947 callers PlayerStatistics::Add`.
- Ported: ShotFired (guns/fire.rs), ShotHit (combat/player.rs flinch, npc/damage.rs, animal/life_stats.rs),
  LifeStoryKill + deathStatName (combat/death.rs, npc/damage.rs killer_stats, animal/life_stats.rs),
  instrument notes (truth/instruments.rs → deployable/media/sound.rs). UpdateTimeCategory monument
  (topology 0x400 or shouldDisplayOnMap bounds from monuments.{size}.{seed}.json) and swimming (0x20).
- Not ported (host feature absent): excavator (IsOfficialServer gate), vine distance (vine never moves),
  horse, recycler, blueprints, missions, fishing, shark, tunnel dweller, cards, MLRS.
- TODO(exact): BaseNPC2.IsAnimal check on ShotHit/deathStatName assumes every animal brain is BaseNPC2.
- ShotHit takes `HitInfo::projectile_weapon` (vanilla's `Weapon`): FlameThrower/explosive RadiusDamage
  leave it null (first A/B out/metabpin/full6 had flamethrower shotsHit in 3 entries).
- Monument-time worse entries (proj-water-s4, gather8-siege-s2, cmds-terrainkill-s3, clocks5-hunt-s3/s4-tt):
  bots teleported to round-number spots inside AbandonedMilitaryBase/harbors/water plant/radtown; the
  same monuments match vanilla to the bit in respawn-inside cases. Cause: LifeStoryUpdate's
  `nextTimeCategoryUpdate` draw is `unpinned_range`, so the sample after a teleport lands at another time.
  TODO(exact): pin category changes from vanilla's UpdateRichPresenceState sends.
- mutate-r5-t1 (accepted): vanilla has an extra death/respawn at ~1796421377, so its previousLife is a 1.5 s
  life; ours' is the 67 s life (born 1796421308) whose revolver shot now also writes weaponStats. Pre-existing
  life-sequence divergence (`statediff <window.end.sav> <ours> --show 23852`), not persistence.

## GetMaxSpeed heartrate effort (fix-maxspeed, pushed 1ae087c3d)
- metabolism/update.rs: effort = estimatedSpeed2D / player_move::get_max_speed (was const 5.5).
  Targeted A/B 39 + 2 entries, 0 changed. clocks-s5 conn 3's +0.098481 step is estimatedSpeed2D
  on one tick (wall-clock input), not this.
- Proof pending: RunMetabolism vectors can't run in the oracle (MetabolismAttribute nodes missing, then
  GetUnmountedWaterFactor needs water). Prove on a det-loop board row with a heavy-armour player
  (calldiff/stepdiff there) once out/det/queue.tsv exists.

## Farm growseed jitter (fix-growseed, pushed d0883399b)
- A post-recording corn RunUpdate lands on the farm's own ±6 s Random (unseeded vs vanilla's); master
  matched hang-spread-s29 / clocks5-hunt-s4-tt by luck. Accepted; TODO(exact) at the draw in farming/invokes.rs.

## Presence pin (fix-presencepin)
- tools/replay presence_sends pins each user's owner-bound UpdateRichPresenceState sends
  (`presence_sends_by_user`); life_story applies those with stamp <= clock in place of ours' 7-14 s phase
  and category. Off under det. A life's first update stays ours.
- Mechanism: LifeStoryStart resets only hasSentPresenceState (BasePlayer.cs:10282); the first
  UpdateTimeCategory waits on the carried nextTimeCategoryUpdate, unrecorded. Ours' first update picks
  another category.
- fix-presencepin2: the pin replaces only the category decision; the 7-14 s timer, its draw and the queue
  run as vanilla's (fix-presencepin froze the timer under pins, so a respawn's first sample landed at
  another phase: build2-portal 22664 driving, gather8-gaps-s11 35380 monument). The four entries pass
  at or under master's ceilings; the deaths-woundroll-s15 / clocks2-warp-s13 accepts were dropped.
- Rejected: matching the first send within 1 s, since its stamp is after ours' update (future-steering).

## Draw census reach (fix-censusreach)
- census::walk dropped records spanning > 2^16 draws: a junkpile SubFill (250 attempts per spawn) spans
  ~250k, so randdiff showed SubFill vanilla 3k vs ours 24k. Not an over-fill: both start these
  populations empty (vanilla skips InitialSpawn after a load) and make the same attempts.
- Junkpile placements 17/14 on det-q-io-small are a shadow: its draw streams part at frame 4.

## JunkPileWater work queue (fix-junkwater)
- spawn_group/junk_water.rs: the list (net uids, Add order, never removed; a killed pile is skipped) and
  each pile's fields live in a net_cached slot (`take_slot`/`put_slot`), run after lifeStoryQueue.
- Boot: vanilla's Time.time is frozen through loading, so each loaded pile's ServerInit enqueue and one
  due UpdateNearbyPlayers (its boot-pinned draw) run before the start frame. det-q-io-small: first in-run
  checks at census frames 18,18,21,21,22,25,29,31 on both sides; the key parts at f40, a shadow of the
  frame-4 stream parting.
- TODO(exact): SimpleBuoyancyUpdate (UpdateMovementFixedTick is cadence only).

## Next
- Det presence: done. det-q-presence (fix-det root repin-presence6: stationary legs in and out of a
  displayed monument, plus short walks) under `rsf.detfill` puts LifeStoryUpdate draws on vanilla's frames
  (+1 frame offset) and gives 6 UpdateRichPresenceState sends that are byte-identical up to the player uid.
  No stepdiff needed. Windows still keep the pins (the timer phase isn't recorded).

## Debug patches used (all reverted)
- RSF_DBGQ (queue/switch/flush traces), RSF_DBGT (inventory tick temperature), RSF_TODFRAC (forced phase),
  RSF_TODSHIFT, RSF_INVEARLY; a tracing subscriber in det::main (subfill debug).

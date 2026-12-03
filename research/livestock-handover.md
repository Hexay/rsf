# fix-livestock handover (2026-12-01, devbox2)

State and open items: research/ai/livestock.md § Open. This file: runs and paid-for facts.

## This push
- livestock/restore.rs `build`: Sight clock from `herd_last.sense` (root cause of lamb 34445's splits).
- gather8-mutate-live: `frame_grid = true`. Runs (base = merge of fix-livestock-b, sense = this fix):
  base 32 differ/120 state≠ (PASS); sense, no grid 33 (WORSE); base+grid 32/119;
  sense+grid 31/119, 26 causes, lamb states equal vanilla's through 1047.834.
- queue.rs: stale TODO dropped (live livestock already run from defaultWorkQueue, fix-livestock-b).

## Push 2
- restore.rs: the prefab's own gait speeds (prefab.rs `gait_speeds`, truth gen2.json) and
  AgeGaitPenalty at build. gather8-mutate-live: all 16 lamb states equal vanilla's, 31 differ,
  116 state≠; `--accept` for RequestAnimalStats #32 (ours now sends OnReceivedAnimalStats).
  A/B vs 071540982: out/livestock/ab-gait (only gather8 moves; the lamb's end pose, acquaintance
  and overgrazed area now equal vanilla's).

## Push 3
- Needs-queue TickFrailty on the live brain (env_owner.rs `Ls::tick_frailty`, livestock/mod.rs
  `tick_frailty`); A/B 7656d00e2 vs head: 0 DIFF / 232 (out/livestock/ab-frail).
- fsm_order: tools/tap FsmQueueTap.cs (Save prefix), replay clock_ticks.rs, clocks/pins.rs `FsmOrder`,
  queue.rs `seed`. Tap det A/B master vs mine: out/livestock/tapab/{a,b} (only boot-frame count,
  app.serverid GUID and wall stamps differ). Recapture: scratchpad recap.sh, own clone
  /srv/agents/work/rust-builds/26139947-livestock (remove when done).
- Lamb 34445 updates at 1099.31: NPCNetworking alert + LookDirection (decode: Entities raw,
  baseEntity flags varint, field 198 LookDirection); vanilla's lamb had a sense target, ours none.
  Traced to an off-grid replay frame at 1082.264 (livestock.md § Open): sense ticks vs vanilla's
  frame record simulated in a few lines of python over rand.jsonl `frames` (tt + cumulative dts).
- livestock-firstsnap-r3 (fix-livestock3): the fsm_order entry; seed tests tests/server/unit/animal_brain_queue.rs.

## Push 4 (fix-frames)
- sim/mod.rs `Sim::split_step`: a grid split step (`clocks::grid::split`, a joiner's handshake)
  runs only schedule `Handshake` (on_network_message, auth_poll), SimTime untouched. Setting
  SimTime.now there lost the split's interval from the next non-grid step's dt (ai8-roam2: an
  extra boar corpse); a split-step `validate` log line split triage causes (now target clocks::grid).
- Proof A/B cfa91cf64 vs candidate: out/livestock/frames/ab-proof — 55 DIFF = exactly the 55
  frame_grid entries; 53 score-equal, vehicles5-carshove state≠ 80→77, gather8-mutate-live 116→117
  (`--accept`ed: lamb end pose 9 mm). Det-twice: out/livestock/frames/det2, 0 DIFF/55 (its FAILs are
  13a3322df's trains truth on a pre-13a binary, both sides).
- framediff --all (proof B runs): 304 split steps in 55/55 entries, 0 on a vanilla frame; before,
  each of those 304 ran a whole extra frame.
- Lamb credits vs vanilla (scratchpad credits.py: rand.jsonl herd_familiar vs trace.jsonl
  CreditFamiliarity): mismatched times 78 → 13. Left: 1026.017 dt, 1030.275 dt, 1039.14–1040.36
  ours-only credits, 1064.664 vs .665, 1084.097, 1092.399.
- Tried, no effect (reverted): deferring non-joiners' events at a split to the next frame (multi_drive).

## Push 5 (fix-latenpt, 88ee588a6)
- A brain animal's NetworkPositionTick runs in the LateUpdate invoke slot (`net_position::LateTick`
  marker, `run_late` from `schedule::invokes::run_late_invokes`); before it sent the previous frame's pose.
- Proof A/B 7c4e9c489 vs c9b6c30ef (both replay-at): out/livestock/frames/ab-late-full3.txt — 119/247
  changed = 20 brain-animal ours.jsonl + 99 det-spawns `site` line only; all score-equal, all PASS.
- Lamb pose sends (trace "pose" line, scratchpad posdiff.py): 11/80 byte-equal on gather8; the rest are
  1–2 frames off from DoTick's jitter (`Random.Range` on Unity's global stream: not derivable, recorded).
- Next: local fix-invokeat (JitterTap for every networked entity + window-save `invoke_at` phases →
  ClockPins.invoke_at → net_position). Then the sourceless pre-window animals (70 entries; scratchpad
  sourceless.py; proposal sent to main).

## Run dirs and tools
- out/livestock/lamb/<tag>/ (run.log, trace/ = shadow state trace); tags base, base2, dbg, sense,
  sense-grid, base-grid. Binaries out/livestock/binV/replay-{base,sense}.
- Credits on ours: `+rsf.trace out/livestock/lamb/trace.toml` (CreditFamiliarity + RefreshHusbandryClocks;
  each live credit records twice: the host copy, then live::apply on the world).
- Vanilla credits: rand.jsonl `herd_familiar` (`other` user, `dt` f32 bits); states `herd_state`;
  start clocks `herd_last.sense` (f64 bits) and `herd_mind`.
- Pose sends per entity: scratchpad possends.py (EntityPosition raw: u64 id at 1, 6×f32 at 9).

## Facts (path:range → fact)
- LivestockAnimal.cs 2059–2097: OnPlayerSensed credits deltaTime×rate within familiarityRadius 20, then TrackTrustedNearby.
- LivestockAnimalFSM.cs 3985–3998: curiousTransition is a tick transition on state_Nothing4, above Rest; 4138–4163
  redirects it to GetUp while off its feet, 4166–4177 to RaiseHead while head down.
- LivestockAnimalFSM.cs 86–136: LanePosition/KeepUpWith (gait from player estimatedSpeed2D, autoBraking).
- LivestockAnimal.cs 3218–3255: CountWalkingAbreast queries brains within 10 m of the player.
- sendcounts.rs:197 vs warp.rs: the warped-window bug behind "animals vanilla keeps still"; fixed on fix-subs.

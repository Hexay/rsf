# Recapture handover (rounds 8-9, fix-recapture)

## Round 9 (from origin/master ec5552fdc)

Captures: out/recapture/{lsspawn/r4, posparent/r1-r4, siege3/*, ageup/*}; scratchpad scripts
lsspawn2.sh, posparent.sh, siege3.sh (`<scratchpad>/recapture/`). Every up/run/down under
`tools/locked.sh vanilla`; the clone runs nothing between scripts.

### 1. Spawnable.Population (c31c924af, 88f36d1d6)

- Tap: the `spawn` record adds `"pop"` = `Spawnable.Population.FilenameStringId` (absent: none),
  read in SpawnTap's postfix (SpawnHandler.TrySpawn sets it before Spawn).
- rsf-net `Line::Spawn.pop`, capdiff `Spawn.pop`; replay `world::apply_spawn_records` (was
  apply_spawn_times) and `tap_spawns::pins` copy it into the pin's `population`; rsf-server
  `WorldPin.population`; `pin_spawn::spawn` uses it for the pin's Spawnable (and AddInstance), also
  for a LIVE prefab, which `placeable` gives no population.
- livestock-spawninit re-pinned from recapture-lsspawn r4 (same name; r3 retired): 27 in-window
  sheep.population spawns carry pop 1267912727, the 2 console spawns none. PASS 4/49, det-twice 0.
- A/B vs ec5552fdc (control A/A all same): livestock-herd-r3, herd2-savepose-r3, sja2-flamepin-s10,
  gather8-animals-r1 same; livestock-spawninit differs only in pins.json and ours.end.sav (15 sheep
  `spawnable.population`). No draw moved: master's ServerInit doesn't read IsPopulationSpawn yet.
- Gotcha (broke wave 184): `regress pin` writes into out/regress/<name>, which every worktree and the
  merge wave share. A re-pin of an existing entry replaced master's inputs (rand/tap/window) with r4's;
  restored from r3 (cp+mv) and checked with master's binary. Pin a re-capture from a private cwd
  (`out/regress` its own dir, the rest of out symlinked: `<scratchpad>/recapture/pcwd`); the wave
  installs the new inputs when the pin lands.
- Gotcha: `tools/ab-bytes.sh` line 84 `skip: unbound variable` when A fails an entry B passes.
- Consumer fix-livestock: drop pin_spawn.rs's TODO(exact) (its line conflicts with this hunk).

### 3. Mortar shell double sends (gather8-siege-s4): no port, cause named

- Per-conn count needs no new capture: s4's tap rows list `conns`; 33068 has 112 EntityPosition rows,
  each to both conns: 112 per conn. The 22 extras repeat the previous send byte for byte (same position
  and network time, every 4th fixed tick = 0.25 s), 2-5 ms later.
- Caller, every send: `SendNetworkUpdate_Position < BaseEntity.TransformChanged < TimedExplosive.TransformChanged
  < BaseEntity.NetworkPositionTick < InvokeHandlerBase.DoTick < InvokeHandlerBase.LateUpdate`.
- Cause: InvokeHandlerFixedTime (NetworkPositionTick, repeat 0.01 on Time.fixedTime) reschedules
  `time + repeat − (time − due) % repeat` in f32. Past fixedTime 256 (ulp 3.05e-5) that rounds to `time`
  every 4th tick, so the next LateUpdate (same fixedTime) fires again: !hasChanged, ticksSinceStopped < 6
  → TransformChanged → an identical send. An f32 model of DoTick from the shell's add (fixedTime
  399.0625) gives exactly s4's 22. Confirmed live: siegelate r1 (siege at fixedTime ≈ 267, probes
  data/probes-posparent.toml) has shell 31933 with 9 double probe sends (gaps 2.6/4.5 ms, both stacks
  as above); earlier windows (fixedTime < 256) none. Copy: out/recapture/siegelate/r1.
- Ours: entity/invoke_fixed.rs ports InvokeHandlerFixedTime under +rsf.lockstep only ("cadence only").
  Port the f32 reschedule (and the same-fixedTime re-fire in LateUpdate) there.

### 4. worlditem-spoil NoClip: vanilla's crane has nothing at ours' NoClip path

- Hunt-12/s6 (the window, can't be re-run): 22763's wake test at +2.87 s ret true; ShouldIgnore until
  +5.10 s; NoClip violations only at 41.59, 68.96, 72.11, 77.77 s. The per-tick test is batched
  (`AreNoClipping` → `TestAreNoClipping`, NativeArray/Span, Burst jobs): not probeable.
- New tap command `rsf.noclipat <player> <ref> <old local xyz> <new local xyz>` (ScenarioPhys.cs):
  `AntiHack.TestNoClipping` on feet + NoClipOffset in `ref`'s frame, plus its overlaps and both
  recheck casts; `rsf.dumpcolliders` takes a tag. Script data/repro/crane-noclip.txt: a fresh
  magnetcrane, then ours' first 4 NoClip paths (spoil-master log t 30.434…, crane-local
  (0.651, 0.477, 7.781) → …) — from s6's spawn pose `708.05,3.76,-682.08` dir `-0.890,0,0.455`.
- Result (out/recapture/crane/{vanilla-server.log, r1}): all 4 `ret False`, **no overlap at all**, ray
  none, sphere none. The point is 7.8 m ahead of the crane, 1 m up; vanilla's nearest crane collider
  there is the magnet: Magnet_Collider_DETAIL (13) / ColliderMagnet (15) MeshCollider bounds centre
  crane-local ≈ (−0.1, 3.56, 10.1), ext (0.91, 0.76, 0.93), i.e. y ≥ 2.8 m above the crane's origin
  at spawn. Ours' hit (13, 32178) must come from a crane pose (arm/magnet lowered) or collider shape
  vanilla doesn't have; the full vanilla collider dump (paths, layers, world poses) is in the log.

### 4b. Crane pose at ours' NoClip (dumpnodes)

- s6's crane snapshots: yaw 1 at spawn, then arm1 = arm2 = yaw = 0 (`yawState %= 1f` on the first
  fixed tick; no driver). A fresh vanilla crane reads the same (`rsf.dumpnodes`: states + Animator
  floats, then 122 node world/local TRS from Crane/Crane_Magnet/Root); same 4 noclipat paths: no hit.
  Copy: out/recapture/crane2. Truth has no crane Animator data (only DoorPoseDump/doorposes.json);
  a CranePoseDump in that pattern is the missing extract (fix-physorder may own it).

### 2. DeployedRecorder.DoStick (dc95090d1)

- Caller (posparent r1 SetParent stack): `DeployedRecorder.DoStick < DoCollisionStick < OnCollision <
  EntityCollisionMessage.OnCollisionEnter`. Ported in deployable/media/recorder.rs; stick.rs split
  into through_explosive / is_own_child / place_on (TimedExplosive unchanged); flight.rs dispatches a
  recorder's first contact there. rsf-client `throw` step; data/repro/cassette-backpack.txt.
- New entry cassette-stick (posparent r1): 24727 pairs and parents to its backpack (bone closest).
- A/B vs master: 18 entries with thrown recorders move; the 4 ratchet "worse" ones were checked by
  statediff group diff: sja3-npcshots-s25, sja2-flamepin-s10, inv4-droplos-s21 = recorder
  `<missing>/<extra>` → paired (its pre-existing ownership/storageBox/pose diffs now count);
  sja3's parent is a neighbouring backpack (35213 vs 35193, flight contact). gather8-gaps-s11
  unmapped 4: ours' recorder 36105 lands on woodbox 32805 and parents; vanilla's lands on terrain
  beside it (flight contact, not the stick). Accepted with that reason.
- Open: the recorder's flight contact point/pose (ours' rot.y 270.0 = spawn rotation: Body has no
  angular tumble for it).

### 6. Gather-clock livestock first-snapshot entries (for fix-livestock)

- sja3-npcshots-s25 (hunt-15 s25 = `reach`/26) and combat4-hurtparent-s16 (hunt-6 s16 = `gaps`/17) predate
  the gather clock (no update_frames_by_user), so admission::grid_after models the frame; calf 35349 /
  cow 34384 get their first snapshot one gather late (rf-livestock research/ai/livestock.md § Round 9).
  Hunt windows can't be re-run, so new targeted windows instead; the old entries stay (they cover
  npc shots / the heli kill trigger, not superseded).
- data/repro/livestock-firstsnap.txt (3 bots; `only N spawn calfmale|cow` beside the others):
  recapture-firstsnap r1/r2 → livestock-firstsnap-r1 (0/48, 4 console calf/cow spawns, 892 gather
  records), -r2 (1/56). recap6-gaps s1 (fresh `gaps`/17; a console calfmale 24233 at 6.3 s, 2111 gather
  records) → gather8-gaps-calf-s1 (34/560). `reach`/26 failed setup (rcon rsf.clearbodies timeout).
  All 3 pins carry update_frames_by_user (3 users); det-twice 0/3. Copies: out/recapture/firstsnap.
- New names only: their inputs were copied into shared out/regress (no master entry changed, no
  install step). `<scratchpad>/recapture/firstsnap.py <run dirs>` prints per-conn first-snapshot times.

### 5. StartAgeTimer draw (livestock-agetimer)

- data/repro/livestock-ageup.txt (livestock.ageScale 0.002, familiarityRate 20, trustToLead 1):
  trust → RefreshHusbandryClocks → StartAgeTimerIfIdle draws `LivestockAnimal.StartAgeTimer` (sheep
  12681, ~31 s in). Pinned as livestock-agetimer from out/recapture/ageup/r1: 0/20 differ.

## Round 8

Worktree /srv/agents/work/rf-recapture, branch fix-recapture from origin/master a08ae153e. Vanilla clone
/srv/agents/work/rust-builds/26139947-recapture (k=26, port 29620), tap build out/recapture/tap-bin. Every
run is in out/recapture/<run>/ (probe.jsonl, server.log, vectors/), with `<run>.summary` (save_error
and Exception counts) and `<run>.run.log`. Each run keeps the old capture's dir name, so vector `src`
keys stay comparable.

Scratchpad tools (`<scratchpad>/recapture/`, thin and not kept): cap.sh (one vectors-run.sh on the
clone), chain1.sh and chain2.sh (the capture lists below), trial.sh (bench one vector dir with fresh
vectors, then restore it), rebench.sh (rerun the kept bench binary out/recapture/bin/vectors-bench on
the tree's data), cmpset.py, reccmp.py and hashcmp.py (old vs new probe records).

## 1. Init-phase save probes: no old set was perturbed

- 14 sets recaptured with the fixed probe (d15d8b8b9): command-block, deepsea-cycle, deepsea-load,
  fridge, heli (4 patrolheli runs), metal-detector, ovens-load, stickbones-load, supply-timers, veh-boats,
  veh-trains, vehicles-load, monument-blocker, swimming-npc. The parent runs whose saves feed the -load
  scenarios were recaptured too: ovens, server-stickbones, and deepsea-open (deepsea-cycle at FRAMES=4700,
  the deep sea open).
- Every new server.log has 0 `Exception` lines, and every probe.jsonl has 0 `save_error`.
- Old runs are still in out/: io13/vec-cb, io13/vec-fridge, ev1/cap-*, npc55/*, exactsmall/cap-ovens-load,
  vectors/server-*, capture/{boats,trains}, exactev/cap-heli-*. Old and new probe records were paired by
  (fn, occurrence). The comparison ignores wall- and boot-dependent fields (t, seq, rrt, creationFrame,
  clk past Time.time) and keys present on one side only (probe config or tap format).
  - Result: every record is identical. The only exceptions are tap-format changes:
    - metal-detector: one killed node with `id:null` (captures before 2026-11-20).
    - ovens: `inv` absent vs `[]`.
    - vehicles-load: `dismountPositions` `[]` vs `null`.
  - heli was compared on its first 4000 records per run: all identical.
- Verdict: the checked-in sets stay as they are. A replacement would hold the same records, and fewer
  vectors where the old dirs were merged from several extractions (command-block: 12 vs 9).
- Base bench (master a08ae153e, `RSF_VECTORS_ALL=1`): 1781 pass, 202 known, 494 skip, 0 fail
  (out/recapture/bench-base.log).

## Train spline identity (veh-trains)

- New include.txt key `watch` (tools/replay probes_vectors_include.rs, emitted as `watch = [...]`).
  `TrainTrackSpline.* watch this` and SetTheRestFromFrontWheelData `frontTS` / `additionalAlt` record the
  spline as `{"spline": <trains.json path>}`. The default args skip it, since it is neither `IsArg` nor
  a value (ref). veh-trains.toml was regenerated: the diff is 3 watch lines.
- Recapture out/recapture/trains: 37 SetTheRest, 74 GetPositionAndTangent and 205 MoveAlongSpline
  records name their spline. Everything else is identical to capture/trains.
- Fresh vectors (out/recapture/trains/vectors) are not committed, because they all skip:
  - SetTheRestFromFrontWheelData: "not ported" (12).
  - GetPositionAndTangent and MoveAlongSpline: "signature: t" (24, 4). The port takes the spline as `t`,
    and the bench has no reader from `this`.
  - TrainCar.Spawn: "no this" (3).
  - Reader side: map `this.spline` → `truth::trains` Spline by `path`. None of these is claimable yet.

## 2. Core bench gaps

Probes: include.txt adds `parentEntity.uid` for get_ServerWorldPosition, PivotPoint, AmmoFraction and
TopUpAmmo, and `links.*.connections.*.owner` (socket neighbours) for BuildingBlock get_modelState and
get_customColour. The core tomls were regenerated with their header `--when` (diff = those graph lines).
core-build.txt drops `set_modelState 2`: a forced model is recomputed by any load's UpdateSkin, in
vanilla too (BuildingBlock.cs:644), so no bench can rebuild it. It adds 3 twig roofs in a row
(RoofLeft/RoofRight are server conditionals). core-bag.txt also sets the deployer and the name. The new
core-bag-load.txt and core-bag-load.toml (SleepingBag.Load) boot its end save.

| item | tags | result |
|---|---|---|
| block with neighbours | BuildingBlock.get_modelState, get_customColour | Fixed by 94147ffda (SaveRestore.InitializeEntityConditionals ported; § Roofs). Claimed: get_modelState 9/9 (incl. core-build-load's 3 restored), get_customColour 6/6 |
| | healthFraction, HasAnySlot, get_OwnerID (block) | pass, committed |
| held weapon + owner | BaseProjectile.AmmoFraction 2/2, SetLightsOn 2/2 | pass, committed. TopUpAmmo 1 pass, 4 skip "no Magazine" (pre-Give calls): not committed |
| crate/player saveless nodes | IsDebugging, get_isClient/isServer, GetParentEntity, SupportsServerOcclusion | Still skip. HackableLockedCrate#3146 is `destroyed: true` at the call (an oilrig crate killed ~4 s in), not a thrown save: no capture can give it a save. BasePlayer#3572: ShouldInheritNetworkGroup 1 pass, 1 skip; get_IsBot 4 skip |
| child + parent | BaseEntity.get_ServerWorldPosition 4/4, PivotPoint 2/2 | pass, committed |
| (core-player) | BasePlayer.IsRagdolling 2/2 | pass, committed. GetHeldEntity 2 fail (`ret: vanilla 4000 ours none`, TODO(exact) body) |
| bag load | SleepingBag.Load | 3 vectors (bd 3572 with deployer, name, favourite, compass), all skip "not ported": the bench has no SleepingBag.Load port registered. Staged in out/recapture/cap-core-bag-load/vectors |

Bench with the committed files: 1810 pass, 202 known, 494 skip, 0 fail. No base vector moved; 29 new
passes (out/recapture/bench-g2.log).

### Claims (round 8, after c68001f88)

Rule check per tag: every vector passes, 0 skip, no known line, and no `TODO(exact)` in the body or
callees. Also checked: the vector compares every effect the body has, and covers each outcome.
- BaseProjectile.SetLightsOn, 5/5:
  - The old vectors couldn't see the update, which is neither state nor a probed callee.
  - c68001f88 sends through `network::send_network_update` (GetSubscribers) only on a change.
  - core-held now probes GetSubscribers, and the scenario adds unchanged-flag calls (62, 66). Vanilla
    records no GetSubscribers under an unchanged call.
  - The pre-fix binary fails the 3 changing calls ("call 0: vanilla BaseNetworkable.GetSubscribers").
- BasePlayer.IsRagdolling, 3/3: the old vectors were all `false`. core-player toggles Ragdolling on
  pl2 (44-46) for the `true` outcome. Every other core-player record is identical to the old capture.
- BaseProjectile.AmmoFraction 2/2, BaseEntity.get_ServerWorldPosition 4/4, BaseEntity.PivotPoint 2/2:
  pure reads, `ret` only.
  - AmmoFraction covers partial and full magazines.
  - get_ServerWorldPosition and PivotPoint cover parentless and parented positions.
- Bench: 1847 → 1851 pass, 204 known, 521 skip, 0 fail. Only these vectors moved.

### Roofs (94147ffda)

- Vanilla restores core-build's roofs at their live states 3408/2128/2768 (core-build-load.txt on the
  clone). The cause of ours' 4048 was the missing Bootstrap pass InitializeEntityConditionals.
- On a live save (`SpawnPins::live_save`) the pass only relinks. A forced refresh of unchanged
  colliders reorders ours' physics world, and ours' NoClip is order-sensitive: worlditem-spoil got
  forced-position RPCs 1179 → 1236, against vanilla's 24. That oversend is open, separate from this fix.
- The bench (`persist::load::spawn_records`) runs the same three post-load passes over its records.

## 3. Regress recaptures

Coordinator's targets (snapshot order, for fix-snaporder): siege-anchor-s12, combat5-rad-s9,
turret-hostile-s7, siege-wire-s3, inv5-takelock-s7, dropmove-holster-s3, proj-water-s4, proj2-anchortie,
frames-animals-r10, antihack3-vineterrain-s32, siege-wire-s2, combat6-fire-s28, clocks3-loot-w8,
combat4-hurtparent-s16. Skip clans-roles-s18 (no scenario).

- The hunt chains can't be re-run (coverage-steered templates on a changed tree), so every target got a
  fresh window of its source template instead. The old entries are kept. Captures:
  - out/botfarm/recap1: 12 windows (3 bots, probes.auto, fresh boot on the clone).
  - recap2: a reach window with probes-windows.
  - recap-rep/r1: data/repro/animals.txt with 3 bots. The old frames-animals-r10 has an empty
    probe.jsonl.
- Every new window has gather clock records (update_frames_by_user, 1618-2456 per window) and sf/stt,
  checked before pinning.
- The 14 new entries were pinned with the commit-built B replay (15f01799e). Ceilings come from the pin.
  All 28 entries (14 old, 14 new) PASS on a fresh B run.
- Vanilla exceptions in the new windows are all fuzzed-RPC or known:
  - s1: Drone.Update_Server NRE (72).
  - s5 and s10: RPC read-past-end and CopyPaste parse errors.
- Snapcount L1 is the total |ordered|+|unordered| distance to vanilla's counts over all (conn, ent)
  pairs, from B run dirs copied to out/recapture/snap/. Each old→new row pairs targets of the same
  template:

| old target (source) | L1 | new entry (template) | L1 |
|---|---|---|---|
| siege-anchor-s12 (hunt-7 auto) | 4961 | gather8-auto-s1 | 396 |
| turret-hostile-s7 (hunt-8 auto) | 7224 | gather8-auto-s3 | 2953 |
| inv5-takelock-s7 (hunt-16 auto) | 1424 | gather8-auto-s6 | 2889 |
| antihack3-vineterrain-s32 (hunt-10 auto) | 4890 | gather8-auto-s8 | 5287 |
| siege-wire-s2 (siege-wire) | 1757 | gather8-auto-s12 | 6538 |
| combat5-rad-s9 (hunt-7 siege) | 7462 | gather8-siege-s2 | 884 |
| siege-wire-s3 (siege-wire) | 5924 | gather8-siege-s4 | 5567 |
| proj-water-s4 (hunt-11 siege) | 1667 | gather8-siege-s7 | 11259 |
| proj2-anchortie (hunt-12 siege) | 3520 | gather8-siege-s9 | 5890 |
| dropmove-holster-s3 (hunt-5 mutate) | 2365 | gather8-mutate-s5 | 5854 |
| combat6-fire-s28 (hunt-9 mutate) | 12249 | gather8-mutate-s10 | 5022 |
| combat4-hurtparent-s16 (hunt-6 gaps) | 2378 | gather8-gaps-s11 | 2328 |
| clocks3-loot-w8 (tapframes-loot) | 2814 | gather8-reach-w1 (reach, probes-windows) | 405 |
| frames-animals-r10 (tapframes) | 900 | gather8-animals-r1 (animals.txt repro) | 117 |

- Snapshot totals (vanilla/ours) per entry: `l1.py` (`<scratchpad>/recapture/`) over out/recapture/snap.
- The pairs share a template, not a scenario, so a row's L1 doesn't compare like with like. Each new
  entry is a gather-recorded window in its own right for fix-snaporder to re-score.

## Load vectors (item 3: 12a084958 tap, 7777d7043)

- No `*.Load` vector ran before: the tap didn't record LoadInfo, and pre's save isn't the loaded record.
  Now a vector probe records `{fromDisk, fromCopy, fromTransfer, msg}` and the bench feeds a Load port's
  `disk`/`msg` from it (docs/net/PROBES.md § Record).
- command-block-load, fridge-load and core-bag-load Load files were recaptured (chain4: only boot clocks
  differ in pre). 1 pass (plain bag #4). 6 known: each port is only its type's own Load body, and
  base.Load's flags, parent (camper module) and inventory run in persist::load.
- To make them pass, the bench needs a Load invoker that runs the whole restore of the record.

## Navtiles herd entry (item 4: livestock-herd-navtiles)

- The window must open before the boot's default navmesh build ends (~21-28 s). `repro run`'s cargo
  step can wait minutes on the build lock, so call `target/sim/botfarm repro run` straight after `up`
  (scratchpad herdnav2.sh). The first try (r1, via task) opened after the build: 4 landings, none at the herd.
- r3: window.navmesh was saved with 6845 tiles pending. 4816 AddTile landed in-window, sheep 12681/12682 on
  (76,131)/(77,131). Vanilla kicks the bot at 37 s (Packet Flooding: the build's hitch).
- Copies: out/recapture/herd/{r1,r2,r3}. Checker: scratchpad tiles.py <probe.jsonl> <rand.jsonl>.

## Tick subscribers (item 5: 561de0888, bb5f25258)

- The Tick probe records the host's `net.group.subscribers.Count`. vector/subscribers.rs lends that many
  bench connections to the group and drops them in restore.
- sense-r2 (out/recapture/herd/r2, same boot as r1, probes-sense.toml) replaces r13's 9 Tick vectors.
  All 6 pass on the merged tree.
- Without the count, #351551 (set) and #416294 (cleared) fail on flags 16384. fix-livestock's
  r13#5897145 known line is dropped.

## ServerInit draw sites (item 6: 838217794)

- RandTap.Sites lists LivestockAnimal.ServerInit's draws (research/ai/livestock.md § Open order); a
  BaseEntity instance gives `ent`. Entry livestock-spawninit, from data/repro/livestock-spawn.txt
  (out/recapture/lsspawn/r3): 24 population spawns (6 specials) and 2 console spawns.
- Uncovered: StartAgeTimer (no draw on a fresh spawn), the ApplyGenes tie, and the devs name pack.
- `repro run`'s `spawn` takes a number for `ahead`, not the word.

## Open (end of round 8)

- Named gap (round 9, accepted in 5014195e2): gather8-gaps-s11 unmapped 0 → 4. Recorder 36105 sticks
  to woodbox 32805 in ours and to terrain beside it in vanilla (703.23, 4.11, -678.83). Cause: the
  thrown recorder's flight pose is still inexact. The first diverging step isn't traced. Both spawn at
  the same pose, and ours' body keeps the spawn rotation (cassette-stick 24721 rot.y 270.0 against
  vanilla's 288.4: no angular tumble), so the contact is found on a different path. Next: probe vanilla's
  Rigidbody pose per fixed step (position/rotation watch on DeployedRecorder) against ours' Body.

- Load vectors (6 known): needs a bench Load invoker that runs the record's whole restore
  (persist::load), so base.Load's flags, parent and inventory are compared too.
- Navtiles landings: live (repro) mode for the navtiles tool (fix-livestock owns it).
- ServerInit sites: the ApplyGenes tie and the devs name pack aren't identifiable from the records.

## Files read

- Round 9 vanilla: AntiHack.cs:233-330 (TestNoClipping, IsColliderBlocking), 1232-1305
  (AreNoClipping batches); BasePlayer.cs:17150-17161 (NoClipOffset/Radius); DeployedRecorder.cs:100-190;
  TimedExplosive.cs:672-717; BaseEntity.cs:2312-2395 (SetParent), 3085-3150 (NetworkPositionTick,
  TransformChanged); BaseNetworkable.cs:830-880; Facepunch.UnityEngine InvokeHandlerBase.cs:20-183,
  InvokeHandlerFixedTime.cs; LivestockAnimal.cs:665-680, 1350-1400, 1785-1800, 2190-2200;
  SpawnHandler.cs:500-527; Spawnable.cs:40-91; ConVar/Livestock.cs.
- Round 9 ours: rsf-antihack noclip.rs:20-200; populate/pin_spawn.rs; entity/invoke_fixed.rs;
  tools/tap/src/{SpawnTap,TapWriter,ScenarioPhys,Scenario}.cs; rf-physorder research/physics/query-order.md.
- Vanilla: BuildingBlock.cs:248-262, 500-650, 840-880 (SetConditionalModel, UpdateSkin, Save/Load);
  BaseEntity.cs:1173, 2160-2180 (links, RefreshEntityLinks); TrainCar.cs:355, 726, 807;
  TrainTrackSpline.cs:160, 294.
- Ours: tools/tap/src/ProbeTap.cs:85-112 (args and watch binding), ProbeValue.cs:33 (IsArg);
  crates/rsf-vectors/src/extract.rs:79 (args = v minus ret); crates/rsf-server/src/vector/trains.rs;
  building/skin/{conditional_env,conditions}.rs; tools/replay/src/probes_vectors{,_include}.rs.

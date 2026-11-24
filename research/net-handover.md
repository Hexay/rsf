# Net handover (continues research/core-handover.md, which is over 300 lines)

## Mount pins taken by the wrong request (round 7, fix-dismount)

Entry herd2-puppetpose. rsfbot1 (ours ConnId 2) was kicked at 10.33 s: InsideTerrain 200, y 3.42 vs terrain 4.40.
- First divergence: conn 2's action #26 `RPC_WantsMount` on vine 34286 (7.021 s). Vanilla refused it. Vanilla
  mounted the player at #29 `SV_Descend` (7.967 s): `VineMountable.Descend` (VineMountable.cs:531-546) turns the
  vine On, then `ProcessMovement` with no launch points runs `DismountAllPlayers` (VineMountable.cs:389-397).
  The pins show the mount and dismount 3 ms apart.
- What ours did: `vehicle::pins::outcome` took any mount pin up to `AFTER` (1.0 s) after the request. So #26
  took #29's pin, 0.95 s early, and left the player on a vine that was not On, at y 3.42.
  `AntiHack.ValidateAgainstTerrain` (AntiHack.cs:954-986) then killed and kicked it. The #31 `rpc_leavetable`
  "vineswingmountable vs player destroy" is that kick as conn 1 sees it.
- Fix: vanilla mounts inside the request's handler (`BaseMountable.MountPlayer` →
  `SendNetworkUpdateImmediate`, BaseMountable.cs:659-707). The tap stamps each `in` packet with the frame
  that handled it (`tt`).
  - `tools/replay/src/vehicles.rs::mounts` writes `after` = the `Time.time` of the frame that handled the
    client's last packet before the change.
  - `MountPin::due` takes the pin only on or after that frame's step (`clocks::grid::reached`).
- Rejected: comparing on the pins' clock (cf3293a68). Ours handles a frame's packets up to about 1 ms before
  the pins' clock reaches that frame, so 22 entries failed (vehicles-ramupdate differ 97 → 135).

Proof: commit-built binaries. A = out/bin/23e07639e… (master + the probe tally only, never pushed);
B = out/bin/5aaf7c49a…
- Control (A vs a copy of A, 8 entries): identical.
- Wide A/B over the 139 entries that mention mounts: every pins.json moves (new field). Behaviour moved in 4:
  - herd2-puppetpose: differ 108 → 34, kicked 1 → 0, state 265 → 168, 81 causes gone. snapcount L1 3919 → 194.
  - deaths3-mountpickup-s33: probes≠ 1446 → 365.
  - deaths4-corpseorder-s8: same verdict.
  - worlditem-spoil: differ 86 → 83, probes≠ 105 → 272 (accepted, below).
- worlditem-spoil accept: base took the mortar ballista's mount pin one request early (#135). Head takes it at
  the RPC vanilla mounted at (tap 831.511 `RPC_WantsMount`, own snapshot 0.85 ms later).
  - Totals: base 171 paired / 105 unequal / 250+387 unpaired; head 393 / 272 / 28+3.
  - New report "site" lines, head unequal by site, all BallistaGun aim chain: ClampYaw 80, ClampPitch 79,
    RotateBallista 54, UpdateManualAim 26, MoveMountAnchor 25, TryRotate 6, CanSeeFirePoint 1, OnPlayerMounted 1
    (pitchTransform.forward, 1 ulp).
  - Sampled values are 1-9 ulps (aimDir 0x3f02fd76 vs 0x3f02fd7c), the known BallistaGun aim gap (memory:
    ballista-aim-exactness).
  - Mount sites: IsSeatClipping 0 unequal, unpaired 81/54 → 28/3.

Still unchecked, keeping the old 1 s window. Close these in round 8 with frame-stamped recaptures:
- 79 mount entries without a frame grid (list: out/dismount/nogrid.txt, `grid=0` rows; e.g. vehicles-ramupdate,
  mortar-r*, siege-wire-s*, vines-descend-s11, netvis-dismountkill, ballista-r5/r10).
- 7 entries with a grid where some pins have no `after` (no stamped packet before them): corpse-gather-s1 3/12,
  hurt-chainsaw-s25 2/6, hurt-fire-s33 5/12, hurt2-helikill-s1 3/12, inv5-weaponmod-s30 1/2, mount-staletick
  1/14, proj-water-s4 1/14.

## ai8-herd 31029: one extra ordered copy at the respawn's EnterGame (rounds 7–8, diagnosed, not fixed)

On master 259d7137f (after fix-tapframes) the entry PASSes with 0 differ. snapcount still shows 31029 sent to
conn ...382 twice by ours (13.570, 13.578) and once by vanilla (13.572).
- `replay joins`: vanilla's second EnterGame batch (e872, g+480, FL) is at Ready +0.079 [phase 87]. Ours' is at
  +0.087 [phase 94], one vanilla frame later. Ours' +0.079 step holds `e2`: the puppet steps' direct sends of
  vanilla's batch copies, which ours' late batch then repeats.
- Pins: `enter_games_by_user` = [0.2593, 0.3361] (pins' clock). Ours' second EnterGame logs at Ready +0.087
  (≈ 0.3449), so ours runs it after the pinned 0.3361. `update_phases_by_user` = [[0.25966, 0.0883], …].
- Cause: ours' update (admission) runs one frame after vanilla's. Vanilla runs UpdateSubscriptions, then
  SendEntityUpdates, then `if (SnapshotQueue.Length == 0 && ...) EnterGame()` in one update
  (BasePlayer.cs:11104-11121). GatherPlayersToUpdate (11070-11097) admits it in the first frame whose
  `realtimeSinceStartupAsDouble` reaches `lastPlayerTick + serverTickInterval`. Ours' 31029 step (+0.079)
  runs before ours' late update has queued 31029, so the step sends it directly, then ours' batch repeats it.
- Tried, reverted (round 8, measured over 200 entries against master bc2f19caf):
  - e55d442b9 (reverted by 913dc0425): `grid_after` floored the phase-estimated send onto the frame grid.
    That fixed ai8's timing (batch at +0.079) but not the duplicate, and 20 entries got worse (state +1..+6,
    differ +1: ai5-roam-warm, ai7-roam, ai8-roam, ai9-bears, attacked-fireball, build2-portal,
    deaths-helispawn-s21, deaths3-prevlives-s3, deaths4-corpseorder-s8, frames-mutate-r1, gather-cooldown,
    inv5-takelock-s7, io-pool-s10, join-metab-alive/dead, metab-respawn-s30, metab2-posy-s24,
    msgs-holster-s36, rtclocks-savereads, temperature-r2). The 10 s phase medians are ms off the frame
    starts, so the floor picks the wrong frame. It is not a port.
  - 185a99180 (reverted): marked steps in a respawn's [StartLoading, FinishLoading] as join (pose only).
    This fixed ai8's duplicate but is wrong. A ReceivingSnapshot player still gets `networkQueue[0]`
    updates: SendEntityUpdates gathers them (4984-5001), and QueueUpdate skips only UpdateDistance (4879).
    siege-anchor-s12 lost 7 `update(target)`s in user 1's 16 s respawn window (differ 33 → 35), and
    deaths-npchits-s14 went 51 → 52. The same flaw is in the join window's rule, just over a shorter span.
- Per-frame `frames` rt can't place the gate: it is read at HalloweenDungeon.Update, 2–27 ms after the gate
  (frames-herd-r9's 18 `subs` records), so every grid point between two frames' rt leaves f vs f+1 open.

## Pinned update frames (round 8: e62410e45 tap + pins, then the admission push)

- Tap `gather` (tools/tap GatherClockTap.cs): per GatherPlayersToUpdate call that moved a lastPlayerTick,
  `{"clock":"gather","f","users":[[SteamID, lastPlayerTick bits]]}` → pins `update_frames_by_user`.
- entity::admission `pinned_frame`: admitted exactly in those frames, at puppet::frame_started of the frame.
- puppet::step on those entries: in the viewer's update frame, held to `deliver_held` (after the frame's
  subscriptions and SendNetworkUpdate queueing): queued in ours → that flush's copy (pose, cache dropped if
  uncached); off its update frames → direct send.
- Proof entries (recaptured, botfarm repro on a clone): gather-herd-r1, gather-herdjoin-r2 (ai8's respawn
  case), gather-herd3-r3 (herd-r9's scenario), gather-herdjoin3-r4. snapcount L1 phase → pinned: 11 → 0,
  7 → 0, 107 → 11, 141 → 19.
- Tried and dropped on the way: admission on `grid::reached` (REACH early) split a frame's flush and its
  deliveries into two steps (doubles, 72 → 31 only); a per-frame "already flushed" record instead lost the
  ordered copy where ours' earlier-step flush had sent it cached.
- Entries with no gather records keep the phase path: every entry except the four gather-* ones. Of those,
  the ones with per-frame rt (captures after 2026-11-20) are car-spawn-wear, clocks3-loot-w7/w8,
  frames-animals-r10, frames-familiar-r12, frames-herd-r9, frames-hunt-r11, herd2-savepose-r3/r4,
  livestock-herd-r3/r4, livestock-hurtdraw-r14, misc15-familiarity-r3, rocket-spawn-ground,
  vehicles-samdip2, vehicles5-carshove. Recapture any with the gather tap to put it on the exact path.

## SnapshotQueue order and the rotation quaternion (round 8, fix-snaporder)

Pushed 945f74288 (4cc8ccc62 queue, f783be9ed tests, 725c6be8b rotation ports, 324eff772 queue_for, merge).
- `entity/net_queue.rs::NetworkQueue` = NetworkQueueList: slot array, LIFO free list, reset on empty/Clear
  (HashSet`1 decompiled with ilspycmd into out/snaporder/hashset/, read only). `gather` = GatherFromQueue:
  up to batch+1 scheduled, null/already-scheduled leave uncounted, removes in enumeration order.
  `Clear(Group)` not ported: vanilla calls ClearEntityQueue only with no group (spectate, relay bots).
- 324eff772: `groups::queue_for` (OnNetworkSubscribersEnter) now queues networkQueue[Update]
  (BaseNetworkable.cs:1446), not the SnapshotQueue. Found via vehicles-ramupdate 84.413: after a partial gather
  of a subscription burst (624 queued, 513 gathered) a car and its module refilled freed slots child-first.
- Proof (out/snaporder/runs1 master→4cc8, runs2 4cc8→324e, runs12 = master→324e; scratchpad scripts
  abscore.py/l1all.sh/orderdist.py are in this section's terms): control master vs copy identical. Every one of
  204 entries' ours.jsonl moves; differ/kicked/state/causes equal to master's in all 204. det-spawns differ
  only by `site` line numbers (mod.rs +1); randlog in combat-kill-s3/ids2-dropzero. snapcount L1 over moved
  pairs master→head 438 → 270 (58 entries better, 15 worse; worst: siege-anchor-s12 14 → 28,
  turret-hostile-s7, siege-wire-s2, clocks3-loot-w8). First-send order Kendall distance to vanilla
  (runs1) 116 entries closer, 15 further.
- The 9 gather-* pairs did NOT move: not a queue-order case. gather-herd3-r3 26132 (NPC) and its held
  sickle 26137 / beancan 26139 spawn in one frame (56.464); vanilla sends the held items one update later
  (56.596/56.688/56.700) with the parent absent from that gather, ours with the parent at 56.469. Open:
  why vanilla's held entities first network one update late (held-item spawn/SetHeld network timing).
- Rotation: GetNetworkRotation reads `bounds::transform_rotation` (StoredRotation / RestoredEuler);
  set_ServerRotation compares with Quaternion == and stores StoredRotation::new. Both claimed (vectors in
  core-entity; bench 1781/202/494/4 → 1786/201/494/0, cap-airdrop#46 known dropped). The bench observes a
  root's `transform.rotation` only when ours keeps its quaternion (vector/fields.rs). Design: no new
  component; StoredRotation already is the kept quaternion with an Euler guard, so Transform keeps Euler
  and the many Euler writers stay valid.
- Rejected, reverted (74f5b26ab, 572ec8c72): BaseEntity.Save rot = eulerAngles(store(Euler(loaded rot))).
  177 entries' state≠ rose ~800 (1-4 ulp baseEntity.rot): regress windows are live snapshots, so vanilla's
  transforms keep their spawn quaternions and save the loaded angles exactly. Right only after a disk load.
- The 15 entries worse by L1 (master→945f74288), traced with an id-filtered queue/send log (temporary build
  in rf-snaporder-gate, never committed; out/snaporder/dbg/*.dbg). No port bug; two causes, both the known
  phase-path update frame (§ ai8-herd, § frames-herd-r9; BasePlayer.cs:11104-11121), plus noise:
  1. Puppet re-send: ours' flush sends the entity 1-3 ms before the pinned step, which then finds it
     unqueued and delivers again (`puppet::deliver`). Base hid it: the entity sat in the over-batch
     SnapshotQueue, so the step skipped. siege-anchor-s12 (conn 6, 626.61: 10 ids), clans-roles-s18,
     combat5-rad-s9, frames-animals-r10, proj-water-s4, siege-wire-s3, turret-hostile-s7.
  2. Chained under an extra parent: held items now share the update-queue batch with their player
     (correct queue, BaseNetworkable.cs:1446), and ours also flushes the player to that viewer where
     vanilla's player update reached it in another update; the items root at the serialized player and go
     ordered (vanilla unordered). dropmove-holster-s3 (23056), clocks3-loot-w8, combat6-fire-s28,
     turret-hostile-s7 44.709. Base matched vanilla only through the wrong queue.
  3. Not worse per event: antihack3-vineterrain-s32, proj2-anchortie (the moved send now matches vanilla);
     combat4-hurtparent-s16, siege-wire-s2 (vanilla sends nothing then); inv5-takelock-s7 (a join batch
     to conn 3 after vanilla's disconnect at 56.6).

## frames-herd-r9 stags 26549–26552: unordered or doubled queued-pose sends (round 8, diagnosed; fixed on recaptured entries)

Trace (`+rsf.trace` on `BaseEntity.ShouldNetworkTo`, `BasePlayer.SendSnapshots`, `Networkable.SwitchGroup`
with `stack`). Pins' clock = snapcount − 9.06.
- 47.605: the step's SwitchGroup out of hiding queues 26549 for all 3 viewers. A SendNetworkUpdateImmediate
  then sends it to all 3 (ordered, as vanilla's) and sets ours' net cache.
- conn#0 (user 0), 47.6634: the step is a queued pose, and ours' flush sends it from the cache, unordered.
  Vanilla's step is uncached (serialized), so vanilla's cache was invalid. Untried candidate: a `!s.cached`
  queued pose invalidates, as a direct one does (puppet.rs `step`).
- conns 1/2: ours' update flushes the queue (cached, unordered) one frame before the step's frame. For
  user 2 that is 1.7 µs earlier on the same pins time; for user 1, 47.6719 vs 47.6743. The step then finds
  it unqueued and sends again, ordered. This has the same root as ai8: the update frame.
- frames-herd-r9 itself has no gather records and stays on the phase path; its scenario recaptured as
  gather-herd3-r3 is on the pinned frames (§ Pinned update frames).

Tooling: probe totals now carry `by_fn` (unequal, unpaired per site), and report.txt prints a `site` line per
site (tools/replay/src/probes.rs, probe_report.rs).

Files read: VineMountable.cs:205-460, 519-712; BaseMountable.cs:540-830; AntiHack.cs:954-1053;
BasePlayer.cs:4790-4810, 13655-13680; rsf-server vehicle/vine.rs, vehicle/mount.rs:120-300,
vehicle/dismount.rs:120-200, vehicle/pins.rs, clocks/grid.rs, entity/antihack.rs:120-260; tools/replay
vehicles.rs, client.rs:60-135, multi_drive.rs:265-290.

## Update-frame gap on the phase path (round 8, fix-snaporder; tried, reverted)

The phase grid admits a player a frame or so off vanilla's admission, and this is the shared cause of
most worse entries. Two attempts to pin the frame without gather records both failed:
- Matching a phase-grid point to a send frame by time (a 4 ms window) helped wide: L1 18484 → 9015.
  It is a tolerance, though, and it made 9 entries fail regress.
- Matching by send-frame identity (`sf`/`stt`, side branch fix-snaporder-frames 263b6439e) is exact
  but useless. An update with nothing queued sends nothing (frames-herd-r9: 219 send frames for 522
  updates), so the missed admissions skip subscriptions, EnterGame and metabolism. Only 11 of 204 taps
  carry `sf`.
- Only the gather tap's records give the admitted frames. fix-recapture is recapturing the 15 targets.
What stayed, each measured alone: stamp-ordered dispatch in `puppet::frame` (inversions 184144 →
101631) and `deliver_after_flush` on pinned frames (gather inversions 3513 → 3217).

Named causes and open items:
- vehicles4-helispawn-s27 conn 1: a Tick that vanilla read 0.92 ms before the flush reaches ours after
  it, because of the replay's frame_lag. TODO(exact) at the grid gate (admission.rs). Running every
  flush frame_lag late moved rows across window edges in 28 entries.
- gather-herd-r1 26223: in-frame order is worse after the flush, because ours' queue lacks the update
  vanilla had queued.
- Held items: see § Held children of a pinned NPC.
- phases.rs PEAK (±2 ms) has no vanilla source (TODO(exact)).
- Gotcha: `+rsf.trace` takes a probes toml (`[[probe]] fn = "…"`), not a fn name.

## Held children of a pinned NPC (round 8, fix-snaporder; diagnosed, fix reverted)

- Vanilla: a held entity spawns limitNetworking (ItemModEntity.OnItemCreated). PlayerInventory.OnItemAddedOrRemoved
  (PlayerInventory.cs:364-376, holdable branch) invokes UpdatedVisibleHolsteredItems at +0.1 s, and its
  UpdateVisiblity_Holster/_Hand clears the limit. Commit b7f61c527 cites :909-914, which is OnClothingChanged's copy.
- Pin path: gather-herd3-r3 ScarecrowNPC 26132 goes alone at 47.5965; held 26137/26139 go in conn 3's next flush
  (47.7273). Ours shows children with the root (`npc::follow`, HiddenWithParent), so all three go in the first flush.
- Tried b7f61c527 (child limited on its own until its own first step), reverted in 2f0e7ad2d: 32 regress fails.
  Child pins carry no track or start at all, so the children never showed (ckpt-gather-r1: vanilla destroys a sickle
  ours never sent). Fix needs identity in the pins: each child's first vanilla send, recorded by tools/replay.
- Live path was already ported: `spawn_group::loadout::give_item` → `holster::on_given_before_watch` (the 0.1 s invoke),
  with the held entity spawned limited (`held::spawn_as`). Ours' trace: NPC 24087's limit at 2.5449, then
  UpdatedVisibleHolsteredItems at 2.6454 unlimits 24104/24113. NPCPlayer.ServerInit's order also matches, because
  `create_prefab_with` joins the group before `npc::server_init` gives the loadout.
- Child pin v2 (530354c5c..4461f4657, reverted in 687b63958..73ea71c60, never pushed): tools/replay `npcs.rs` sets a
  child pin's `first` only when the child's first Entities `sf` is later than its root's; `animal::puppet`
  limits that child and shows it then (`Event::Show`). It hits the target: gather-herd3-r3's held 26139/26137 go to
  conn 3 at +0.1349 vs vanilla's +0.1308. The L1 is 5 better and 6 worse (herdjoin3 9→18, animals 20→26, auto-s1
  4→12). In each worse entry ours serializes once and serves the other conns from cache; vanilla sends each conn
  ordered. A first version that ordered by tap time without `sf` marked every child (174 entries moved): use a
  send frame or nothing.
- Vanilla repro (out/snaporder/repro-r2-*.jsonl, 3 bots, ScarecrowNPC 25113, held 25118/25120):
  - +0.10 s: UpdateVisiblity_Holster invalidates each held entity 3 times (flags scope, SetParent,
    UpdateHeldItemVisibility). Both conns' first sends then go out ordered in one frame (sf57866), the same
    batching as `entity_updates.rs`.
  - +0.28 s: EquipTest → ScarecrowNPC.EquipWeapon → SetHeld + UpdateVisibility_Hand invalidates the chainsaw again.
  - After that, nothing invalidates either entity for the rest of the window (6.4 s).
- Open: gather8-auto-s1's 29180 goes out ordered in 3 frames (72450, 72453 at +12 ms, 72475). The repro shows no
  invalidator at a 12 ms gap. Find it before re-applying the pin (revert the reverts).

## TransformChanged's NetCache (round 8, fix-snaporder)

- Vanilla's BaseEntity.TransformChanged starts with InvalidateNetworkCache (BaseEntity.cs:3143). Each site was ported
  as its own push and A/B'd alone on all entries:
  - position_net (d2f732594): 0 bytes. The branch never runs in the corpus.
  - physics bodies (c400b3598, `item_physics::net_position`): 170 entries moved, L1 149 better / 11 worse.
  - players (70114330a, `entity::position_tick::tick`): 0 bytes.
  - TimedExplosive (10b62d368, `weapons::flight::moved`): 52 moved, L1 32/8.
  - BaseVehicle: covered by net_position (physx/bodies.rs `start_with`).
- The physics-body push's 11 worse entries have two causes:
  - (A) Boot burst. A pinned body starts changed, so ours sends 7 TransformChanged where vanilla, at rest, sent
    none: frames-herd-r9 backpacks 24149/24151, chicken corpse 21464. The fix is a start-state pin, `at_rest`
    (tools/replay `rest_pins.rs`, `item_physics::rest_pins`). It needs a connection that saw the body from
    before the start mark to its own end, with no destroy and no GroupLeave of its group. It is empty on every
    entry, because every botfarm conn's Ready comes after start-1. The other quiet bodies are `rest_unproven`
    and get a validate line. Missing input: each body's ticksSinceStopped at the start mark (probe
    NetworkPositionTick before it).
  - (B) Tick phase. Mid-run bodies tick at the mean rate (rtclocks2-contacts 31989, rotport 43462, herdjoin3
    31329, misc15 23954). This is not pinnable from the tap: each InvokeRandomized repeat draws
    Random.Range(±rate×0.05), and ticks at rest send nothing. Missing input: the invoke's draws or a tick probe.
- TimedExplosive's 8 worse entries: 7 are a thrown cassetterecorder.deployed (760079751, not a TimedExplosive,
  positionTickFixedTime false). Ported in 6d14e9ea0: `thrown::create` starts `net_position::start_synced` for
  such a prefab, and its flight steps only mark it changed. Sends now match (10 vs 10). L1 4 better / 1 worse.
  The worse one, sja3-npcshots-s25 35342, is an unported parenting: vanilla parents the cassette to backpack 35193
  at +0.0555 s (GroupChange). See the TODO(exact) at `thrown::create`.
- The 8th is gather8-siege-s4's mortar shell 33068, still open. Vanilla shows 0.002–0.005 s double-send gaps.
- Gotcha: the tap logs one record per EntityPosition broadcast, under the first conn. Count sends, not per-conn
  rows.
- Next steps (round 9):
  1. Cassette parenting. Missing input: the stack of the SetParent that parents a thrown cassette recorder
     (probe BaseEntity.SetParent with stack in a repro of the throw).
  2. Mortar shell 33068 (gather8-siege-s4). Missing inputs: vanilla's per-conn send count (the tap has
     one row per broadcast), and the caller of its 0.002–0.005 s double sends (probe TransformChanged and
     SendNetworkUpdate_Position with stack).

## Identity admission on gather8 (round 8, fix-snaporder-frames; stopped)

- The identity-only commit 30714dd7b re-scored on master over all 221 entries: master 221/221 pass, identity 214/221.
- The 14 gather8-* entries are byte-identical, because master already admits gather records by identity (the
  gather clock).
- The 7 worse entries are the old sf-only taps, e.g. clocks3-loot-w7 55→76 differs. Master's differ counts for
  reference: gather8-animals-r1 2 (frames-animals-r10 8), gather8-reach-w1 37 (clocks3-loot-w8 77),
  auto s1/s3/s6/s8/s12 23/11/93/84/32, gaps-s11 34, mutate s5/s10 18/28, siege s2/s4/s7/s9 25/17/22/10.

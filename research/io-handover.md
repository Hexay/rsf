# Electricity handover (fix-io31)

## io16 (branch fix-io42, worktree rf-io6), 2026-11-21

Line stopped here (user). Open: live strobe check on ours (`data/scenarios/io-strobe.txt`, vanilla
out/io15/strobe, scratchpad `io41/ours.sh` with `+rsf.trace` on `StrobeLight.SelfDamage`; expect two
immediate SelfDamages at a generator-fed enable, one switch-fed).
- Float text: `rsf_antihack::Enforcement` (`reason`, `message`) and `InsideTerrain::log_line` print
  G7; console lines in `entity/antihack_log.rs` (Enforcing warn at debuglevel >= 1, terrain info).
  Vanilla text: out/botfarm/hunt-10/s28/vanilla.log. A fractional kick isn't measured live (repro
  bots are owners: AntiHack ignores them).
- RCON `Command::parse` = Newtonsoft 13 (decompile out/io42/newtonsoft/): number token text kept,
  null Identifier rejects. Left: hex/octal number tokens, a bad `Ip`/`ConnectionId` field.
- BasePlayer.ToString + `_name` cache (`Player::to_string_cache`): vectors server/player-tostring 2/2.

## io15 (branch fix-io41, worktree rf-io6), 2026-11-21

Done: queue items 1 (AntiHack/RCON float text, io16); 2 (strobe) open, see io16.
- ReactiveTarget turret path done: `deployable/electric/target_hit.rs` (IsHitOnCollider: bone part
  via `.bone`, posed via `target_colliders::parts`, `Geom::closest_point` ≤ 1 cm), io/device.rs
  (early return when lowered, collider path for HitBone 0 + AutoTurret + bullet/arrow, damage /
  `turretDamageScale`). `Geom::closest_point` = rsf-physics `shape/closest.rs` (Collider.ClosestPoint).
- Needs a rebake: the board is a convex built-in Cylinder the baker skipped (PHYSICS.md § Built-in
  meshes). Staged bake `out/physics-stage/io41/26139947/` (scratchpad `io41/bake.sh`: task
  physics:bake args + `--target-poses`/`--door-sweeps`, install 26139947-io; then bv4-bake).
  Trial with `RSF_REGRESS_COLLIDERS`/`RSF_VECTORS_COLLIDERS=<staged colliders5.bin>`.
- Evidence: scenario `io-target-turret.txt` (probes `data/vector-probes/io-target-turret.toml`),
  vanilla out/io41/tt3 (pins out/io41/tt3-pins.json), ours out/io41/o3 (staged bake, scratchpad
  `io41/ours.sh <name> [colliders]`): 12/12 IsHitOnCollider rets equal (main, main+knockdown, miss,
  base F/F, 2× main+bullseye knockdowns, main only), damage 50/50/100/100/50, 3 resets, target
  health 245 = vanilla. Shared bake (o4): 2 hits, health 248. Left: hit points differ ~2 mm on the
  board and 2 cm on the base box (shot origin/aim cone, not the target); `rsf.dumpio` and
  `ResetTarget` aren't ours' scenario commands.
- rsf.end now flushes probe.jsonl/trace.jsonl before exit (`probe::trace::finish`); before, both
  ended empty on scenario runs. Turret `rsf.call` FireAttachedGun / PlayerStoppedLooting and
  `rsf.set` nextIdleAimTime / targetAimDir: `autoturret/scenario.rs`.

## io14 (branch fix-io40, worktree rf-io6), 2026-11-21

Run dirs (vanilla, install 26139947-io, PORT=29320, TAP_BIN=out/io13/tap-bin): out/io15/<name>, vectors
out/io15/<name>-vec, capture runner scratchpad `io15/cap.sh <system> <probes> <name> [save]`.
- Generator reconnect: not a bug on this tree. Vanilla (`data/scenarios/io-reconnect.txt`, run
  out/io15/reconnect2) lights `l` 9 frames after `g2` is wired post-kill; ours does too: host tests
  `io_wire` (light) and `io_command_block::a_generator_wired_after_a_kill_powers_the_block` (the
  handover's exact flow) pass. Vectors `data/vectors/io-reconnect` (probes `io-reconnect.toml`,
  `when.ent` = the det-run ids): 80/80 incl. the kill's ClearConnections and g2's ConnectTo/Init.
- Args::int / uint64 = Mono `int.TryParse` / `ulong.TryParse`: `rsf_vectors::cs_parse::int32/uint64`
  (mscorlib's `TryParse*IntegerStyle`, decompiled to out/io15/mscorlib/Number.cs with
  `DOTNET_ROLL_FORWARD=Major ~/.dotnet/tools/ilspycmd -t System.Number …/Managed/mscorlib.dll`).
  42 vanilla rows (`cs-parse-int.txt`, tap `rsf.parseint`) in `cs_parse/vanilla-int.txt`, all equal.
  Rust's parse differed on surrounding white space ("  7 ", tabs) and "-0"/"-00" for ulong.
- Static SAM (`deployable/sam/heal.rs`): Die (via `combat::hurt::die` / `hurt_call::die_call`,
  before plugin routing: SamSite.Die doesn't call base), SelfHeal, PostServerLoad; own-schedule dues
  `Dues.heal`, lockstep `SamSite.SelfHeal`. `samsite.autoreloaddelay`/`staticrepairseconds` read
  from convars (`sam::convar`). Vectors `server/sam-heal{,-load}` 5/5 (bench gained `lifestate`,
  `staticRespawn` fields). Measured: bullets do 10% to SAM_Static (5000 → 500), the deployed SAM
  takes none; explosions kill.
- Replicated convar sets re-send (`conn::replicated::on_replicated_var_changed`, from
  `convars::get_or_set` when the shown String changes); unit test `a_replicated_set_updates_the_mirror`.
- StrobeLight (handover io28 "SelfDamage twice at enable"): explained by vanilla's probe
  (out/io15/strobe): the wire's UpdateHasPower and the generator's Init force update 1 s later each
  run `InvokeRandomized(SelfDamage, 0, …)`, so two immediate SelfDamages (a switch-fed strobe gets
  one). Vectors `data/vectors/io-strobe` 15/15 (SetStrobe/ServerEnableStrobing now traced; invoke
  name is vanilla's bare `SelfDamage`, census key unchanged via `tick::method`). Not live-checked on ours.
- ServerMgr.OnReplicatedVarChanged vectors `server/replicated-var` 2/2: vanilla fires once per
  shown-text change (7, 7 again: none, 7.50 → "7.5", redmoon true/1/false: True, False), as ours.
- Telephone: SetPhoneState is its own port (vanilla's doesn't call SetPhoneStateWithPlayer), with
  `rsf_io::device::media::phone_state_set`'s MarkDirtyForceUpdateOutputs on every set; the poll
  mirror only syncs `in_call`. Scenario `io-phone.txt` (CallPhone 1 → WrongNumber → Idle on Idle):
  vanilla's post queues the phone. Vectors `server/io-phone` (SetPhoneState 2/2, wiring from the
  save; `@IOEntity`/IO wire keys aren't settable on the server bench) and `io-phone` (passthrough
  2/2). The server bench gained the `IOEntity._processQueues` static (`rsf_io::vector::queues`,
  shared with the rsf-io bench; registered in io/queues.rs).
- Fridge bench "destroyed-pre id map": the trace resolves callee `Entity` args to net ids at flush,
  and the shim killed first; `fridge_vector::do_server_destroy` now flushes before the kill (any
  shim that kills inside the traced call needs the same). Calls 0-1 now match. #78 stays known on a
  new cause: the kill re-enters ours' DoServerDestroy port, and `vector/callees.rs` takes every
  depth-1 record, so its cancel/CloseAllLooters join. Fix there: stop at the second depth-0
  record (check no other shim relies on two). Removing the Trace resource doesn't help: the probe
  scope holds a clone.
- Next (coordinator, after batch 216): ReactiveTarget turret path, then AntiHack/RCON float text,
  then a live strobe check on ours (two immediate SelfDamages at a generator-fed enable). If batch
  216's regress moves a SAM entry (SelfHeal now schedules on replays), bring measured vanilla
  evidence, not an accept.
  - ReactiveTarget scoping (io/device.rs `reactive_on_attacked`): turret hits carry HitBone 0, so
    they all go through the collider path first; `turretDamageScale` alone changes nothing. Pieces
    to port: `IsHitOnCollider` = the bone transform's own enabled Collider, `ClosestPoint` within
    1e-2 m (rsf-physics `vanilla/obb.rs` has a box closest_point; part→bone is
    `ColliderLibrary::part_bone`, posed parts in `target_colliders::parts`). Then the scale is
    `damage /= weapon_fields(w).turret_damage_scale` (initiator has `autoturret::Brain`) before the
    bullseye ×2. Evidence needs a scenario turret shooting a target (no targeting of targets in
    vanilla: drive `AutoTurret.FireGun` via rsf.call).

## io13 (branch fix-io39, worktree rf-io6), 2026-11-21

- Mono number parsing ported: `rsf_vectors::cs_parse` (mscorlib `Number.ParseNumber`, the lossy
  18-digit `NumberToDouble`, `NumberBufferToDecimal`, `DecCalc.VarR8FromDec`), invariant culture.
  `Args::float` (GetFloat = `float.TryParse`), new `Args::vector3` (GetVector3), `to_float` /
  `to_int` / `to_vector3` (Facepunch ToFloat/ToInt/ToVector3 = `decimal.TryParse`) and convar
  sets use it. Evidence: 78 vanilla rows (`data/scenarios/cs-parse.txt` with the tap's
  `rsf.parse`, `ScenarioParse.cs`) in `cs_parse/vanilla.txt`, all bit-exact; gatherfarm30's
  teleportpos garbage case (`ÿþÀ` / U+FFFD) is a test (origin).
- Gotchas the rows pin: ToFloat has no exponent ("1e3" fails → default), keeps "-0.0" as -0 but
  "-0" as +0, takes a trailing sign ("5-" = -5); GetFloat takes exponents, Infinity/NaN, refuses
  trailing signs, overflow fails (default), "-0.0" is +0.
- Not done: `Args::int`/`uint64` still use Rust `parse` (vanilla `int.TryParse`, Integer style:
  surrounding white space, leading sign).

## io13 (branch fix-io38, worktree rf-io6), 2026-11-21

- CommandBlock ported (host `io/command_block.rs`): Load/Save, RPC_SetCommand,
  SERVER_RequestOpenPanel, and the rising-edge run (rsf-io `cable::command_io_state_changed`
  asks; `console::run_printed` with `Source::CommandBlock`: admin, RconOnly refused, prints the
  reply or `Command '<line>' not found`, as vanilla). `use_player` runs as the last player's
  connection. Vectors: `data/scenarios/command-block{,-load}.txt` → `data/vectors/server/command-block{,-load}`
  (probes `data/vector-probes/server/command-block.toml`); Load/Save skip on signature (Vector-Skip).
  Host test `tests/io_command_block.rs`. Tap: `rsf.rpcstr <tag> <player> <Method> <text>`
  (`ScenarioRpc.cs`) calls a string-payload RPC.
- Fix: `BasePlayer.ShowToast` is `SendConsoleCommand` (no bot `BotCommand`): toasts no longer set
  a bot's IsDeveloper/IsAdmin (`entity::rpc::send_console_command`).
- IndustrialConveyor SetSwitch/IOStateChanged/GetPassthroughAmount vectors (`data/vectors/io-conveyor`,
  `data/scenarios/io-conveyor.txt`): set_switch's Reserved9/10 clear confirmed. The conveyor invoke
  names are now vanilla's bare `ScheduleMove`/`Unbusy` (census key unchanged via `tick::method`).
- Open: in the host harness a generator spawned and `connect_to`'d after another's kill left the
  consumer at 0 (disconnect/reconnect works). Not chased; the real wire path is the RPC.

## io13 (branch fix-io34, worktree rf-io6), 2026-11-21

- RespawnableLootFridge ported. Server side in `loot/fridge.rs`: the cycle, the countdown as a
  `refresh::Countdown` with action `ELAPSED`, the power gate, first looter. Save/Load are in
  `loot/fridge_disk.rs`; the power side is `rsf_io::fridge` (IOStateChanged → CloseAllLooters).
  Truth: loot.json's `reducedLootSpawnSlots`/`fullLootSpawnSlots` (`LootTable.reduced_slots`).
  It is no longer in OWN_LOOT, so RPC_OpenLoot opens it.
- Gotcha: vanilla's ServerInit runs after Load and resets `refreshesUntilFullSpawn`. Ours does
  the same, but not on a live snapshot (`SpawnPins::live_save`: the bench, window replays).
- DoServerDestroy runs from `entity::kill` before the IO teardown. That is vanilla's order: the
  countdown is cancelled, then the unplug's CloseAllLooters.
- Vectors: `data/scenarios/fridge.txt` (2–3 s cycle via rsf.set, generator→switch power) and
  `fridge-load.txt` (boots the first run's det-end.sav). They go to `data/vectors/server/fridge{,-load}`
  (probes `data/vector-probes/server/fridge.toml`, hand-edited) and to `data/vectors/io-fridge`
  (rsf-io, `io-fridge.toml`). Run `RSF_VECTORS=RespawnableLootFridge` on the server bench for the
  current pass/known/skip counts. known.txt covers the in-Kill Cancel/CloseAllLooters and
  DoServerDestroy, plus the PostServerLoad Open-off (which the live save skips). Open: on a pre
  node that was already destroyed, ours' callee ent reads None. That is a bench id-map question
  (`fridge_vector::do_server_destroy`). Vector-Skip covers Load and Save
  (LoadInfo and SaveInfo are not recorded). The tap now records `Nullable<T>` args
  (`ProbeValue.IsArg`: the value or null), so StartLootRefreshCountdown's `float?` has vectors.
- New bench statics: `Network.Net.sv.lastValueGiven` (settable: a vector that makes items takes
  vanilla's next uid) and `ConVar.Server.<Era>k__BackingField` (0).

## io13 (branch fix-io32, worktree rf-io6), 2026-11-20

- WaterTreatmentWaterTank ported (`rsf_io::tank`, host `io/tank.rs`; DEPLOYABLES.md). The
  broadcast's SetWaterTank, CleanUp and Refresh are in `rsf_io::treatment`, so the catchers now
  produce at the tanks' rate. Vectors: `data/scenarios/io-tank.txt` (a gearbox into a tank, plus
  a catcher), 23 in `data/vectors/io-tank`, all pass. No world we run has a plant (it is not on
  the 26139947 bigmap). Not ported: the console commands and the ServerVars.
- `rsf_io::tick::server_init` now dispatches the classes that need nothing from the host (solar,
  wheel, sliding door). This keeps spawn.rs under 300 lines. The tank's ServerInit,
  DoServerDestroy and set_Pressure are host ports (`io/tank.rs`). Their server-bench vectors are
  in `data/vectors/server/tank` (8, from `data/scenarios/tank.txt` and a hand-edited
  `data/vector-probes/server/tank.toml`; don't regenerate it without keeping the DoServerDestroy
  state). The invokers in `io/tank_vector.rs` run the base chain by hand: the health init and the
  DecayEntity variance draw for ServerInit, IOEntity's shutdown for DoServerDestroy. Post reads a
  snapshot of the destroyed node (`kept_node`).
- fix-io32 was pinned as batch 173. fix-io33 (branched from it) has NPCAutoTurret's constant
  overrides in `autoturret/npc.rs`. GetMaxAngleForEngagement and HasFallbackWeapon have vectors
  in `data/vectors/server/sentry-overrides` (sentry-target scenario). TargetScanRate,
  CheckPeekers and HasAmmo have no server caller (vector skip). Sentries get no IO node: their
  prefabs have no slots and aren't roots (agreed with main).
- fix-io35: WaterTreatmentFlowRateBroadcast.Refresh has vectors (8 in `data/vectors/io-broadcast`,
  `data/scenarios/io-broadcast.txt`, all pass, forced 500 and cleared included). The list is
  rooted as the static `broadcasters.*.Tank` (tank net ids, read into `World::treatment_tanks`).
  Extract with `PER_SHAPE=8`: the default 2 drops the forced call (same shape as a rate change).
  Vanilla's `force_flow_rate` sets forcedFlowRate then calls Refresh (seq 4 in the capture).
- fix-io36 (stacked on fix-io35-pin): the plant's console commands (host `io/treatment_cmd.rs`, in
  `admin::COMMANDS`; bodies in rsf-io `treatment`/`tank`): force_flow_rate (calls Refresh, as
  vanilla), get_num_listeners/broadcasters, force_pressure, debug_wtp_pressure (tanks in id
  order; vanilla's FindObjectsByType has none). The tank/catcher field ServerVars now reach the
  graph live (`treatment_cmd::set_convar` from `convars::apply`). Tap: a `ConsoleSystem.Arg`
  param records as its FullString and the Reply as `ret`. Replies format floats as Mono
  `Single.ToString()` (`rsf_vectors::cs_format::single`, 7 significant digits, not shortest
  round-trip). 18 vectors in `data/vectors/io-broadcast`, all pass. The bench now reads the
  broadcaster list from the static when recorded (older captures: tank nodes in id order).
- fix-io37 float-text audit: `rsf_vectors::cs_format` (single G7, double G15, fixed_single F/N,
  vector3) is the one place client-visible numbers become text. Evidence: vanilla rows in
  `data/scenarios/cs-format.txt` (G7 incl. both E forms, Vector3 F2 at midpoints, deepsea),
  asserted in cs_format's tests and `tests/server/unit/conn_convars.rs`. Fixed: convar replies
  and plugin `ConVar.String` (stored value stays exact: `convars::shown`/`display`), craft
  `float_arg`, deepsea.settimetowipe, PhysImpact signal arg, director weather vars, status
  connected seconds (was whole seconds; vanilla prints the float), Vector3 in entity.spawn,
  puzzlereset and the Bradley console lines, N0 in the hammer/repair toasts. Left: AntiHack
  messages (internal tracing only), RCON JSON number→string (Newtonsoft G15, edge case),
  `console_args::Args::float` parsing via Rust `parse` rather than `to_decimal`, plugin-side
  float text (CoreCLR host, shortest round-trip). A runtime set of a ReplicatedVar (e.g.
  `watertreatmentwatertank.maximumpressure`) isn't re-sent to clients.
- SAM (fix-io16b) landed in batch 157. bones2 is installed, so vectors no longer need
  out/io13/truth-sam.
- Queued (from npc55's fresh-world triage): port IOEntity.MarkDirtyForceUpdateOutputs. It
  accounts for 21 only-vanilla rows: ElectricGenerator ×20 and one microphonestand. IOEntity
  (~line 1030) does `Invoke(MarkDirtyForceUpdateOutputs, Random.Range(1, 1))`, one shared-RNG
  draw per call, so the draw order matters. Check it on a fresh-world boot (npc55's lc3 vs
  vfresh6). Order: after io32 and NPCAutoTurret, or sooner if it turns out cheap.
  Done on fix-io33 (`io/force_update.rs`): after Init, a root's one-shot moves from rsf-io's
  handler to lockstep's (`rsf_io::Io::take_queued`; `Invoke::ForceUpdateOutputs` through
  `entity::invoke_lockstep`, on npc58's carry). It only moves under lockstep or a fresh fill.
  Fresh lockstep boot vs vfresh6: 3683/3683 takes, no divergence, start rows 20/21 (due 1).
  The 21st is the microstand IO: vanilla's place key prefixes the parent scene GO
  (`/microphonestand.deployed.static (1)/…`), which is `determinism::place`'s child-hierarchy
  case (npc's). Negative: the Init draw stays on `io.rng`. Vanilla's census has no
  IOEntity.Init draws, so a lent draw would take another site's.
  Fresh-boot runner: scratchpad `fresh.sh`, i.e. npc55's loop. It needs `+rsf.lockstep 0.03125
  +rsf.detfill out/npc55/vfresh6 +rsf.pins out/npc55/bootpins4.json`. Without lockstep the
  takes read 3660 on master too, so don't trust a run that lacks the
  `lockstep: start frame` line.
- RespawnableLootFridge is unblocked (fix-npc56 landed, batch 165). It comes after MarkDirty.
- Next after the tank: RespawnableLootFridge. Build it on fix-npc56's LootContainer refresh family
  (the invoke clock move in `loot/refresh.rs`), once that lands. Scoping:
  - Prefab: `fridge_respawnableloot.static` (2291424085), chain RLF → Fridge → ContainerIOEntity.
    requiresPowerToOpen, blockPlayerItemInput and initialLootSpawn are all true; refresh
    900–1200 s; refreshesForFullRefresh 4. It is not on the bigmap, so vectors need a
    `data/scenarios` spawn.
  - IO part: ServerInit's Reserved10, IOStateChanged → CloseAllLooters (EndLooting, in `panel`),
    and the CanBeLooted gate (`loot/container_io.rs` can_open).
  - Loot cycle: ServerInit → SpawnFullLoot → RefreshLoot (full or reduced slots,
    openedSinceFullSpawn, refreshesUntilFullSpawn) → AdvanceRefreshCycle →
    StartLootRefreshCountdown. Save/Load carry refreshesUntilFullSpawn and openedSinceFullSpawn.
    NoItemInput is set at ServerInit and PostServerLoad. OnStartBeingLooted sets FirstLooterId
    and item ownership.
  - Reuse `loot/refresh.rs`: its Countdown and `Invoke::SpawnLoot` are LootContainer's, so the
    fridge needs its own invoke kind or a variant. Reuse `loot/fill.rs` FillLoot too. Before
    porting RefreshLoot, check that truth loot.json holds the reduced slot set.
  - fix-npc56 adds `loot/refresh_clock.rs`. Its `invoke_countdown(world, e, Countdown { started,
    length, action }, delay)` runs as a one-shot handler under lockstep and as entity::invoke
    otherwise. It also has `end_lockstep_record` and `take_start_rows`, both keyed by action, and
    makes `refresh::Countdown` and `running` pub. The fridge adds its own action
    "RespawnableLootFridge.OnLootRefreshElapsed" and routes it in invoke_actions and
    schedule/invokes.

## io13 (branch fix-io16b, worktree rf-io6), 2026-11-20

- SamSite targeting ported (`deployable/sam/`): ServerInit (target-type statics, rig, TargetScan
  invoke), TargetScan/SetTarget/ClearTarget, FixedUpdate (lead, aim error, yaw/pitch pose),
  WeaponTick/ReloadVolley/FireProjectile (tube origin, ammo UseItem, muzzle effect), Save. Lockstep
  invokes, else own dues (`schedule.rs`); none on replays. `Targets` = ISamSiteTarget.serverList +
  MLRSRocket.serverList.
- The rig needs bones.json `parent` + `local` (BoneDump.cs, staged
  out/truth-stage/io13/bones2, a superset of the installed file). Without it: eye/tubes at the root,
  and 5 WeaponTick vectors fail.
- Vectors: `data/scenarios/sam.txt` (mlrs.txt's MLRS firing past three SAMs), 56 in
  data/vectors/server/sam: 31 pass, 21 known (`sam/known.txt`: currentEnergy not encoded, destroyed
  targets recorded null, target velocity outside the closure), 4 skip (Save signature; ServerInit
  `allowedContents`).
- Tooling, all additive: rsre FieldFacts (an interface only entities implement is an edge) and
  packet `Written`; probes-gen `roots` (static entity lists), graph edges for write-only entity
  fields, nested-class holder fields (`mostRecentTargetType.*`); tap records ISamSiteTarget args.
  Merged with events1: its HELD table and the nested holders are one map (`held()` in
  `tools/replay/src/probes_vectors_parts.rs`), and both read and written fields go to state under
  the holder's path. Regenerating ch47-reinforce.toml would add `roots = ["BaseMountable.Mounted"]`.
  That needs a recapture, so the checked-in file is left as it is.
- Gap (a), routed: heli/balloon IsValidSAMTarget need rigidbody sleep/kinematic (ours has none);
  balloon inflation, parachute mountTime and drone control are not ported either. These return
  not-a-target (`targets.rs` TODOs), so only MLRS rockets are targets today.
- Not ported: SelfHeal/Die (static SAM respawn), the `samsite.*` convars (defaults, TODO).

## io13 (branch fix-io14b, worktree rf-io6), 2026-11-20

- Fresh-world IO: scene instances whose slot arrays differ in length from the prefab's
  (generators 8 outputs vs 6, timerswitch 11/8, alarmsystem 2/1) now take truth mapspawn `ioSlots`
  (`tools/truth/src/MapSpawnDump.cs` → `entity::map_spawn::scene_io_fields`). A fresh cached-map
  boot gives 166/166 scene wires (157 before) and 0 post-spawn flag diffs. This needs the staged
  `out/truth-stage/io13/mapspawn/mapspawn.json` installed. Recycler Reserved11, DoorManipulator
  flags and the mic chain were already equal (npc53, scene_target_door, `data/fresh/mic-chains.toml`).
- SmartAlarm Save/Load/InitShared (`deployable/electric/alarm.rs`, hooked from `io/disk_fields.rs`):
  title, body and subscriptions persist (before, the text was lost on restart). Verified:
  io-saves sa0/sa1 → `replay statediff out/vectors/io-saves2/det-end.sav --roundtrip`, both equal.
- Player IO parts: all six have rsf-io `Device` nodes. Their trivial overrides (ConsumptionAmount,
  IsRootEntity) live in the `Kind`/`Device` dispatch tables. Open: SamSite targeting (ServerInit,
  FixedUpdate/TargetScan/Set/ClearTarget, Save), not IO; ReactiveTarget.OnFlagsChanged colliders,
  which need a bake of movableColliderRoot children (like `.door`).

## io13 (branch fix-io15b, worktree rf-io6), 2026-11-20

- io-saves round trip: two map industrial doors were saved Open|Busy. Vanilla's own reload
  (`io-saves-reload`, out/vectors/io-saves-reload2) clears Busy at PostServerLoad, as ours does.
  The roundtrip's vanilla model now does the same (`statediff/roundtrip.rs`): 1039/1039.
- SamSite targeting, the plan (main approved; not started in code):
  - Module `deployable/sam/` after `autoturret/schedule.rs`: lockstep invokes, else own dues; no
    invokes on replays. ServerInit sets the four `SamTargetType` statics from this SAM's
    vehicle/missileScanRadius (a world resource: they are static, the last ServerInit wins), then
    `InvokeRandomized(TargetScan, 1, 3, 0.2)`. Prefab fields come from `PrefabInfo.io` (SamSite is an
    rsf-io kind).
  - Targets = `ISamSiteTarget.serverList`: PlayerHelicopter, HotAirBalloon, Drone, Parachute,
    MLRSRocket, added at Spawn and removed at DoServerDestroy (List order), plus
    `MLRSRocket.serverList` for missiles. TargetScan picks the first that is above eyePoint,
    `IsVisible(eye, 2·scanRadius)` (`entity::guards::is_visible_from`) and IsValidSAMTarget.
  - The aim: eyePoint = root · EyePos (bones.json, fixed under the root). FixedUpdate leads by
    projectile speed × speedMultiplier, with sin(3t) aim error; rocket speed from rocket_sam's ServerProjectile.
  - WeaponTick/FireProjectile (ServerProjectile ported): the tube origin goes down the bone chain
    re-posed by the yaw (Euler(0, y, 0)) and pitch (z = Lerp(15, −75, …)) local rotations.
    bones.json `parentBone` (BoneDump.cs, staged out/truth-stage/io13/bones, additive:
    642/642 records equal without it) gives Tube N → turret_pitch_axle → root_piston → … → rig_yaw.
  - Gap (a), not approximated: PlayerHelicopter/HotAirBalloon.IsValidSAMTarget read
    `rigidBody.IsSleeping()` / `isKinematic`. Ours has no vehicle rigidbody: sleep only exists as
    replayed `Reserved7` pins (sleep && !mounted). It needs a body-sleep state from the vehicle
    line or the probe, else helis and balloons can't be targets.
  - Vectors: scenario with a powered SAM with ammo and a minicopter spawned ~80 m up beside it (it
    falls: awake). Probe TargetScan/SetTarget/WeaponTick/FixedUpdate (cap). `rsre queue SamSite.ServerInit`
    lists callees first (BaseEntity.Get*Velocity, BaseMountable.ConvertVector, ContainerIOEntity
    inventory hooks).

## io13 (branch fix-io13 → fix-io13b, worktree rf-io6), 2026-11-19

fix-io13b (from b458540f, the coordinator's trailer-free copy of fix-io13):
- Hopper (rsf-io `hopper`, host `io/industrial/hopper.rs`): Power In, QueueScan invoke →
  industrial queue, DesiredPower 8, industrial storage = the parent box's inventory, mount flags on
  `SetParent` (`children::parenting`; truth `BoxStorage.HopperMountType`). Vectors
  `data/vectors/io-hopper`: 10/10 Hopper calls (187 pass, 0 fail). Vanilla mount flags confirmed
  (box 1024, barrel 512); host test `tests/io_hopper.rs`. Not ported: the item intake, which needs
  the ItemTrigger/RaycastOriginPoint/MoveTarget geometry from the client bundles (`rsf-assets-scan`).
- LiquidContainerCrude (rsf-io `crude`): CanAcceptItem replaces LiquidContainer's, maxStackSize
  2000/prefab, refuses more than 2000 crude, item lock (host `io::liquid::crude_request`), restored
  maxStackSize. `liquid::accepts` now takes the offered amount. Vectors `data/vectors/io-crude`
  (standalone tanks; c3 refuses 2500): 14/14. Car tanks now get nodes; car regress unchanged.
  Not ported: the host's player-move gate for liquid containers, and the vehicle-module
  `AllowWireConnections` exception.
- The six comma-listed rsf-server tags are now split one per line. The 50 slash-listed tags
  (`/// port: A.M / B.M`) stay: the speed session rewrites every multi-method line after testsplit.
- Save/Load (2026-11-20): CommandBlock and OilSwitchBroadcast (`io/disk_fields.rs`, forDisk),
  OrientableLight (`electric/orientable_aim.rs`, rcEntity.aim; SERVER_SetDir not ported). Load keeps
  the values as components from `persist::load::on_spawned`: `SavedRecord` is taken in `post_load`.
  Verified on a vanilla save: `data/scenarios/io-saves.txt` (default + `rsf.set` instances, then
  `InvalidateNetworkCache`, as a field set skips `_SaveCache`) → `det-end.sav`, then
  `replay statediff <it> --roundtrip`: every field equal, incl. map oil switch 1407 (0.5).
  Tags only (logic existed): SeismicSensor/SlidingProgressDoor/WheelSwitch/CardReader/
  IndustrialStorageAdaptor/ContainerIOEntity/ItemBasedFlowRestrictor.Save.
  SearchLight.Load/Save fixed the same way (it read `SavedRecord` at save time): io-saves sl1's
  aimDir was lost before, and the round trip is now 1032/1032 equal.
- LiquidContainer.SetConnectedTo/ConsiderConnectedTo (rsf-io `liquid`): a purifier's storage
  skips its purifier in CheckPushLiquid and IsConnectedTo. Vectors `data/vectors/io-purifier`
  (storage wired back into its purifier): 4/4; without the check #3 fails (ours pushes into 3572).
- ContainerIOEntity.PostServerLoad (`io/disk_fields.rs`, from `persist::load::post_load`; not on
  replay snapshots): Open off. Measured: `io-saves.txt` saves og (FuelGenerator) and eg
  (ElectricGenerator) Open, `io-saves-reload.txt` boots that save (SAVE=… beside the m2 .map):
  vanilla clears og only; ours the same. The roundtrip's vanilla model now applies it too.
  Gotcha: `generator.small` is an ElectricGenerator, not a ContainerIOEntity.
- Tags: IOEntity.IsConnectedTo (both overloads), IOSlot.Clear, PaddlingPool.GetNormalisedFillLevel,
  StrobeLight.SetStrobe (both overloads).
- Oil pumps (rsf-io `oil`): OilSwitchBroadcast receivers/Broadcast/TotalOutputLevel; WaterCatcher
  OnOilSwitchToggled, UpdateOilWarmUpFlag (Reserved6), IsOilWarmingUp, OnWaterMoved/
  ClearWaterMovedFlag (Reserved10), PostServerLoad (not on replay snapshots), Save. AddResource waits
  out the warm-up, scales by the multiplier, takes the crude stack limits; `Kind::OilSwitch` carries
  OilOutputMultiplier (`io/disk_fields.rs::load_kind` on restore). Vectors `data/vectors/io-oil`
  (`io-oil.txt`: delay 5 s, a second switch at 0.5, power loss, re-power): 23/23. io-saves round
  trip 1038/1038 equal. Also fixed for every catcher: `itemToCreate` from truth's "item:x" (all
  made water) and `collectionRates` per prefab. tools/truth inlines the WaterCatcherCollectRate asset
  in entities.json (`PrefabDump.Entities`); `prefab::node_of_prefab` flattens inlined `$type`
  objects to `field.key` (the vectors' paths). No rates in source: default 0, so a catcher without
  truth/vector rates collects nothing. Staged `out/truth-stage/io13/26139947/entities.json` (a full
  boot; install that file only). Until installed, our catchers collect 0. io-climate (re-extracted
  `--per-shape 20`) and io-kinetic's CollectWater re-captured with the rate fields.
  Gotcha: a probe's `like` overwrites its own `roots` (ProbeConfig.cs): put roots on the source.
- WaterTreatmentWaterCatcher (rsf-io `treatment`; catcher `treatment` flag): ServerInit/
  DoServerDestroy (receivers), ToggleProducing (Reserved3 = flow > 0), CollectWater (flow share in,
  else evaporationPerMinute out), RemoveResource. The bigmap's 2 pipe producers had no node before.
  Vectors `data/vectors/io-treatment` (flow 0, forced 120, back to 0): 5/5. Not ported:
  WaterTreatmentWaterTank and FlowRateBroadcast.Refresh/force_flow_rate (no world we run has a tank;
  rate stays 0). Also: `liquid::remove_item` zeroes the amount (Item.Remove); `graph::World`
  defaults are vanilla's convars (OilProductionStartDelay was 0 on our server, so the rig timers ran
  1200 s instead of 2100 and oil pumps skipped the warm-up).
  Gotcha: every restored catcher skips ServerInit's AddResource(1). SaveRestore runs Spawn then
  Load, so the saved inventory and flags win (statediff `a_loaded_window_saved_at_once_is_identical`
  on siege-wire-s1); creating the item on a live snapshot also shifted ids (herd2-puppetpose).
  A disk load still takes that item's uid in vanilla (ReturnUID is a no-op): rsf-server
  `persist::spawn_takes` replays the Spawn loop's lastUID (takes, then each record's item
  RegisterUID) after the map entities. Push checks include `cargo test -p replay --bin replay statediff`.
- Queue3 (c1d0e6c5..): GetLiquidItem/HasLiquidItem/GetLiquidCount accessors (the latter two
  traced, vectors io-liquid); IOEntity.Spawn, get_CrudeItem tagged (Vector-Skip: can't encode).
  Valid Vector-Skip reasons: unreachable by any scenario, or state the probe can't encode.
- LootInventory in the server harness: `loot/inventory_fields.rs` (`inventory.itemList.*.
  {info.shortname,amount,info.itemType}`, `inventory.maxStackSize`; the rsf-io liquid mirror
  follows slot 0, `io::liquid::mirror`). `probe::io_sink` also feeds `+rsf.trace`, so rsf-io
  traced getters appear in a server port's calls. ContainerIOEntity.DoServerDestroy:
  `data/vectors/server/io-liquid` (its invoker opens the record to span base's Shutdown). The calls
  diff found 4 `item.is_some()` sites that vanilla does as HasLiquidItem() (traced): fixed.
- ElevatorStatic load path (`deployable/elevator/static_load.rs`): Load (Elevator's floor/lift
  too; from disk Reserved3 off, floorDisplay), Save (floor, spawnedLift, the top's floorList,
  floorDisplay), PostServerLoad: a disk load runs `statics::update_floor_positions` 1 s later
  (fresh maps share it via `map_post`); a live snapshot takes the shaft from the saved floorList.
  Static-ness is the class now (`static_load::is`), not a known shaft. Vectors
  `data/vectors/server/elevator-static` (every det boot loads the m2 save's 3 shafts; fields in
  `elevator/fields.rs`); the top's UpdateFloorPositions is known.txt (its floors come from a
  trace, outside the probe graph). statediff's vanilla model: Reserved3 off, empty floorList.
- Open: a fresh io-kinetic capture fails Sprinkler.DoSplash #2872 (vanilla moved
  DynamicObjectsTrigger.transform.position; not modelled); the checked-in DoSplash is unchanged.
- Pending (rustframework-3): a fresh electricity capture fails 12 checked-in checks (callee RNG
  field since 779e3dcb; det-mode GetFrameBudgetForQueue unlimited). On the next recapture of an
  electricity dir: refresh where only the shape changed, raise value diffs as port questions.
- Regress (-j 2), all PASS with scores unchanged: io-fuelgen-s10, io-devices-s10, io-pool-s10,
  car2-damage, decay-vehicles-s20, vehicles-ramupdate, combat5-flame-s26, combat6-fire-s28,
  vehicles3-deepsea.

Vectors: `data/vectors/io-devices2` (scenario `data/scenarios/io-devices2.txt`, probes
`data/vector-probes/io-devices2.toml`; capture: install 26139947-io, PORT=29320,
TAP_BIN=out/io13/tap-bin, FRAMES=2400). 415 pass, 0 fail. These cover FuelGenerator, SmartAlarm,
SeismicSensor, ReactiveTarget, ElectricFurnaceIO, SamSite, CableTunnel, CommandBlock,
DeployableBoomBox and Telephone (passthrough only). Dispatch is in `vector::device_calls`.
Batteries feed the furnace and the boombox, because only batteries query DesiredPower. The other
rsf-io vector dirs are unchanged: all pass.

Fixed: DeployableBoomBox `ServerTogglePlay` (On + MarkDirtyForceUpdateOutputs) now runs inside
UpdateHasPower, as vanilla does, and the RPC toggle goes through the graph too (before, it never
marked the outputs dirty). The host keeps the DeductCondition clock (`sound::condition_clock`,
vanilla's branch).

Ported (tags only, logic was inline): IORef.Get/Set/Clear, GetQueueType,
HasBlockedUpdatedOutputsThisFrame, TouchIOState, RFManager.GetListenerSet/GetBroadcasterSet,
WaterCatcher.IsFull/hasResource, ElectricalDFlipFlop.DetectShortCircuit. Comma-listed tags in
rsf-io are split one per line, because rsre reads only a line's first method. Six such tags in
rsf-server are left as they are.

Regress (-j 2): io-fuelgen-s10, io-devices-s10, io-pool-s10, car2-damage, decay-vehicles-s20 and
vehicles-ramupdate all PASS.

Open:
- `vector::IoPort::ignored` drops FuelGenerator/SamSite inventory and ElectricOven entirely,
  because the host owns them.
- RespawnableLootFridge: not in any world we run (truth has it only in loot/prefabs). Left alone.
- The queue remainder is mostly Save/Load and getters (`out/io13-queue2.txt`).

Files read: vanilla FuelGenerator, SmartAlarm, SeismicSensor, ReactiveTarget, SamSite,
DeployableBoomBox/BoomBox, CableTunnel, CommandBlock, Telephone, LiquidContainer(+Crude),
WaterCatcher, ElectricalDFlipFlop, RespawnableLootFridge, Hopper (overrides only), RFManager.
Ours: rsf-io `device/*`, `vector/*`, `rf.rs`, `catcher.rs`, `liquid.rs`, `logic.rs`, `graph.rs`;
rsf-server `deployable/media/sound.rs`, `io/device.rs`, `base/storage.rs`, `loot/panel.rs`.

## io12 (branch fix-io12b, worktree rf-io11), 2026-11-19

Branch `fix-io12b`: the name fix-io12 was taken by an older merged branch.

Verified against vanilla. Install 26139947-io, run dir `BOTFARM_REPRO_RUN=repro-io12b`, probes
`data/probes-io.toml`. Both sides were compared with `replay probes` (calls, args, rets and
`this.*` watches):
- FuelGenerator (`io-fuelgen-s10`, script io-fuelgen.txt). The 12 UseFuel calls are equal, and so
  are every pendingFuel value, the currentEnergy/flags, TurnOn/TurnOff and the dry turn-off.
  "Rounds once from double" is consistent with vanilla, but no reachable input can tell it apart
  from plain f32. Fuel per tick is 1 and 3 s × 0.069444, and a simulation of 800k ticks gives
  identical bits either way.
- SmartAlarm (IOStateChanged sequence + flags), SeismicSensor (SetRange, power, landmine
  Explode → SetVibrationLevel(1) with range/level/flags, SetOff +3.0 s, passthrough), wall cabinet
  (ContainerIOEntity fallback) and every UpdateHasPower in the window (sequence diff empty),
  ElectricFurnaceIO.UpdateHasPower, Telephone passthrough with no call (0), ReactiveTarget
  (inputs, bullseye hits 100→50→0 knockdown, ignored hit while down, auto reset +6.0 s, RPC
  Lower/Reset, main-collider hit; flags and knockdownHealth equal). These are in `io-devices-s10`
  (script io-devices.txt).
- PaddlingPool (`io-pool-s10`): its Save is now equal to vanilla's. Before the port, the end
  state lacked WaterPool, ioEntity and syncVars. Unverified: FilledUp, because the bot cannot
  move a liquid into a pool.

Ported: PaddlingPool (`rsf_io::pool`, see DEPLOYABLES.md § IO graph). SeismicSensor.SetRange is
now traced.

Tooling:
- rsf-io probes take `this.<field>` watches (`Sink::enter_this`, see PROBES.md).
- The repro `swing` step takes `bone=<StringPool id>` and `at=x,y,z`. The reactive target's
  plate colliders are not baked, so it is hit on its base box `at=0,0.07,-0.38` (from
  `rsf-physics list --detail`).
- Selective gate: rsf-io traced names are coverage tags, and porttags maps
  `crates/rsf-io/src/device/` by them (REPLAY.md § Selective gate). Entries keep "no rsf-io
  coverage" until their next run, so the first merge-wave refreshes them.

Open:
- io-devices: ours sends an extra `signalfromserverex` + `takedamagehit` on the landmine hatchet
  hit (traps/combat).
- Telephone calls are untested, because the bot has no way to read the random number.
- Goal-2 classes, in order:
  - RespawnableLootFridge (the IO part is small: Reserved10 = requiresPowerToOpen at ServerInit,
    CloseAllLooters when unpowered, CanBeLooted). The class itself is a loot-respawn container
    and is not in this world.
  - LiquidContainerCrude: no IO override (only canAcceptItem/stack size/lock), so it can go into
    `INHERITS`. Doing so gives nodes to modular car fuel tank modules, so check the car entries.
  - NPCAutoTurret: probe vanilla Init/IOStateChanged on `sentry.scientist.static` before giving
    it a node, because AutoTurret's IOStateChanged would shut down an unpowered On turret.
  - WaterWell, the airfield terminals (ChargeUpIOEntity, SyncVars), CoalingTower,
    WaterTreatmentWaterTank and WaterTreatmentWaterCatcher (it needs the tank's
    `WaterTreatmentFlowRateBroadcast`): none of these monuments is on the 26139947 bigmap, so
    they cannot be verified there.
  - Hopper (469 lines): not started.
- PaddlingPool splash (Sprinkler grid) and OnInventoryDirty's update.

## io11 (branch fix-io11, worktree rf-io11), 2026-11-19

Done (rsf-io `device/`, `Kind::Device`; DEPLOYABLES.md § IO graph):
- typeChain fallback: `kind::of_chain` / `ported_class` / `INHERITS` (ContainerIOEntity,
  PressButton_TrainTunnel, Invisible/RentableShopVendingMachine, SpinnerWheel, BigWheelGame,
  GasStationCarGarage; each checked in the decompile for IO overrides). `of_type` adds "Signage"
  (Plain 0) and falls through to `device::of_type`.
- Ported: FuelGenerator (+RPC_EngineSwitch), SmartAlarm, SeismicSensor (Notify from landmines
  and TimedExplosive, range RPC/save/load), ReactiveTarget (inputs, RPC_Reset/Lower, hits),
  ElectricFurnaceIO, SamSite (consumer + outputs + ToggleDefenderMode), CableTunnel,
  CommandBlock, DeployableBoomBox, Telephone, ModularCarGarage.
- Unit tests: `crates/rsf-io/tests/device.rs`. They cover the fallback map, a generator powering a
  lamp (40 out, fuel clock, dry → off), seismic range and hold, reactive knockdown/lower, and SAM
  outputs/mode.

Gate checks passed: the clippy set (rsf-server and rsf-io) is clean and porttags lint shows 0 missing. A filtered
regress run of 5 entries all PASS: clocks2-vending-r1 0/13, turret-flap-s12 96/391, turret-hostile-s7
49/377, signal-physimpact-s16 36/565, combat5-flame-s26 56/651. `porttags select` picks ALL, because
rsf-io/device has no port coverage, so the full set runs at merge.
Not verified against vanilla: no repro or probe was run (out of budget). The script is ready:
`data/repro/io-fuelgen.txt`, with probes appended to `data/probes-io.toml` (FuelGenerator.UseFuel/TurnOn/
TurnOff, the lamp's UpdateHasPower). Next: `up --probes data/probes-io.toml` on install 26139947-io,
then run io-fuelgen. Check pendingFuel: UseFuel rounds once from double (Mono), an assumption.
Vectors: none recorded for device classes.

Needed their own port (subclasses with IO overrides, so no fallback): RespawnableLootFridge
(IOStateChanged → CloseAllLooters), LiquidContainerCrude / WaterWell / PaddlingPool (liquid
overrides), WaterTreatmentWaterCatcher (CollectWater), NPCAutoTurret (ServerInit SetOnline/
peacekeeper, ShouldApplyInterference false), AirfieldAirdrop/CallChinookTerminal (ChargeUpIOEntity).

Open:
- Hopper (item scan queue), ChargeUpIOEntity terminals, CoalingTower, WaterTreatmentWaterTank,
  the liquid subclasses above, and NPCAutoTurret (needs its interference exclusion first).
  ElevatorStatic and ConnectedSpeaker belong to NPC53.
- SAM targeting isn't ported, so `has_target` is always false. Ammo is the first ammoType stack,
  where vanilla's `ammoItem` is sticky.
- ReactiveTarget is missing the turret collider path, turretDamageScale, and the moving colliders.
  The bullseye/knockdown effects use the bullseye bone. The ammo/parent/fuel mirrors run once per
  frame, where vanilla reads them live.
- CommandBlock's console run is a TODO.

## io31 (branch fix-io31, worktree rf-io6)

Goal-3 gaps at the start (decompile vs ours):

| class | ported before io31 | lacked |
|---|---|---|
| TeslaCoil | OnRepair, CanDischarge, Discharge, DesiredPower | live OnRepair: repro-io25 r11's hammer hit was a MeleeHack reject (bot aims at the bounds surface, off the collider), so no repair ran on either side |
| NeonSign | power/aux frames, frame loop, SetAnimationSpeed, UpdateNeonColors | `textureIDs` never set: Signage.UpdateSign's `FileStorage.Store` CRC not computed, so SwitchToFrame's `SetFrame` never sends for uploaded frames |
| FogMachine | PostServerLoad (rsf-io `fog::post_server_load`) | live check impossible in a window replay (live snapshot skips it) |
| SnowMachine | MotionModeEnabled, temp trigger (io27) | nothing |
| WaterPurifier on a campfire | Cook / CheckCoolDown from the oven | never live-checked |
| AudioVisualisationEntity (+ ConnectedSpeaker) | ServerUpdateSettings | OnFlagsChanged R8 rise: GetAudioSource, `Client_PlayAudioFrom`, `connectedTo` (saved `connectedSpeaker`) |
| ItemRestrictedWheelSwitch | rotation, passthrough | OnItemAddedOrRemoved's `AddClanScore(EnableWaterTreatmentPlant)`: no AddClanScore at all |

Done (repro runs under out/botfarm/repro-io31/, earlier vanilla boots' runs renamed `upN-rK-*`):
- NeonSign/Signage/PhotoFrame: upload ids = `rsf_deploy::file_storage::crc` (Ionic CRC32 of
  bytes + type byte). `data/repro/io-neon-frames.txt` (run 1 of boot 1, overwritten later):
  vanilla's end save held both CRCs (3463206112, 658244617), ours equal; 1/22 (mission states).
- Speaker links (rsf-io `audio.rs`, host `io/audio.rs`; DEPLOYABLES.md § Speaker links):
  `io-audio-link.txt` (`up1-r3-audio`): 0/36, PlayAudioFrom/StopPlayingAudio and saved links
  equal. Spawn `microphonestandio.entity` alone: the bot never sees the stand's child.
- TeslaCoil OnRepair live: `io-tesla-repair2.txt` (`swing … centre` = hit at the bounds centre;
  1 HQ metal of the 2 the repair costs, so it stays below max: full repair runs
  OnRepairFinished instead). Vanilla probe: 1 OnRepair; HQ −1 and the coil equal; 2/32
  (building_planner spawn, mission states, background).
- Gearbox clan score: `clans/score.rs` (AddClanScore → AppendScoreEvent + Changed(Score)), called
  on every gear removal with a rotator (`fuse::gear_removed`). Unit test only (no live repro: the
  wheel is at the water treatment plant).
- Goal 2 (RunConveyor 22 vs 21 in repro-io30 r1): not ours. The 21 shared calls match to 0.01 s;
  ours' 22nd is at +90.46 s, past vanilla's last probe record (+89.95 s, its capture end):
  the replay lingers `client::LINGER` 3 s past the last packet. Fixed in the tool:
  `probe_report::within_capture` drops ours' records past vanilla's last one.

Open:
- Ours armed 0 probe functions in every io31 repro replay (`probe.fns.json` empty, even with
  `--probes data/probes-io.toml`): `scope::ports()` (inventory) came back empty in that
  target/sim/replay build. Unexamined; io30's runs paired.
- DeployableBoomBox has no IO node, so it can't be a speaker source yet (its UpdateHasPower,
  GetPassthroughAmount, CalculateCurrentEnergy overrides).
- Campfire WaterPurifier still not live-checked; FogMachine PostServerLoad needs a restart
  scenario (window replays skip it). Other `clan.scorefor*` events (TODO in score.rs).
- After a `repro down`/`up`, run numbering restarts at r1 under the same run name: move old
  run dirs aside first.

## io30 (branch fix-io30, worktree rf-io6)

- RunConveyor probe pairs now (`#[hit]` + hand `probe::call` with `this.multiFrame*`; the
  `#[port]` macro can't supply watch values). Vanilla's probe watches the same fields
  (data/probes-io.toml).
- io29 r3's 870/900 = strict mode: vanilla's run 15 stopped after pass 3 (wall time > 1.5 ms),
  run 16 resumed there (metal only, wood 30 deferred a run) — read off the
  ReceiveItemTransferDetails RPCs. Ported (`conveyor_frames.rs`: resume/skip, end clear,
  refresh reset); the stop is a pin `conveyor_frames` {net id: [[run, output, input]]}, run =
  1-based ordinal from the pins' clock start (time keys failed: probe t vs pins' clock 7.3 s
  apart in r3). Unpinned: runs complete.
- Evidence gap: the stop itself is inferred. Synthetic r3 (out/botfarm/repro-io30/r3synth, probe
  watch values written from the RPCs) → box amounts equal, probes 0 unequal. Live
  repro-io30 r1 (fixed script): 21 runs, vanilla never entered strict mode, pin empty, box
  amounts equal, 0/69 differ. A run that does hit strict mode still needs capturing.
- io-conveyor script: SvSwitch/ChangeFilters are IsVisible(3); stand at (-257.5, 443) — the
  south spot (-259.5, 441) has an oak collider in the way. Warm vanilla degrades after ~3 runs
  (items not given, wolves): `repro down` + `up`.
- Ours ran one RunConveyor more than vanilla in live r1 (22 vs 21 records), no state effect;
  unexamined.
- Translations truth staged: out/truth-stage/io30/translations.json (TRUTH_BIN=out/truth-bin/io30,
  install 26139947-io). Name sort verified: repro `data/repro/io-adaptor-name.txt` (Name en +
  stack, then Name de), run repro-io30n r1; with a private truth dir (out/truth-stage/io30-truth:
  links + the staged file, `+rsf.truth`) box order/amounts equal vanilla; without it all 5 slots
  differ. Left: slot 5 `heldEntity` net id (tool1's held-entity ids), doplace (pre-existing).
- Goal 3 (TeslaCoil OnRepair, NeonSign SetFrame, Fog/Snow PostServerLoad, Campfire
  WaterPurifier, AudioVisualisationEntity, Gearbox clan score) untouched; repro-io25 run logs
  (tesla-repair, neon, fog, snow) exist from earlier agents. Partial ports already exist
  (`io/tesla.rs` OnRepair, `deployable/signs/signage.rs` NeonSign SetAnimationSpeed /
  UpdateNeonColors): start by listing what each class still lacks, not from scratch.

## io29 (branch fix-io29, worktree rf-io6)

- IndustrialConveyor: rsf-io `conveyor` (IO side, Kind::Conveyor) + `industrial`
  (FindContainerSource, NotifyIndustrialNetworkChanged on pipe connect/Disconnect/
  ClearConnections); host `io/industrial/conveyor*.rs`, `storage.rs`. RPC_ChangeFilters,
  Server_RequestUpToDateFilters, save/load. Bot `pipe` step (pipe tool).
- Repro `data/repro/io-conveyor.txt`, run dir `BOTFARM_REPRO_RUN=repro-io29` (r3): 0/67 actions
  differ; state: two box.wooden.large `contents[].amount` differ (vanilla 870, ours 900 on one
  stack, and its complement) — vanilla ran RunConveyor 19× (probe.jsonl); ours' count not
  checked (ours' probe pairing showed 0 paired). Next: count ours' runs (ScheduleMove pins are
  recorded: rand.jsonl `DoTick/IndustrialConveyor.ScheduleMove`, 19), then the filter phase.
- Name sort (goal 2) written, not verified: `adaptor_name.rs` reads truth `translations.json`
  (new `tools/truth/src/TranslateDump.cs`: GetServerTranslation per language + ranks by vanilla's
  InvariantCultureIgnoreCase compare). Not dumped yet: run `SERVER_DIR=<install>
  DEST=out/truth-stage/io29 RSF_TRUTH_ONLY=translations tools/truth-run.sh`, then install
  translations.json into out/truth/26139947 and repro a Name sort (io-adaptor-sort with
  sort_mode 0). Localization source decompiled to out/decomp/26139947-extra/Rust.Localization.
- Goals 3–4 untouched.

# fix-io28

Branch `fix-io28` (worktree `/srv/agents/work/rf-io6`), pinned 7df9ee8f as fix-io28-pin (batch 15:
io28 on master e21ff79b + batch 14 pins). IO ports:
`cargo test -p rsf-io --test vectors --test prefab`; IO world check:
`RSF_IO_WORLD=<vanilla server.log> task io:world`. Docs: docs/server/DEPLOYABLES.md § IO graph
(Industrial, Invoke jitter), REPLAY.md § Draw log (DoTick sites). Earlier work: git history.

## Done

- io25–io27: see git history.
- io28:
  - DoTick jitter pinned in replays: `tools/tap/src/JitterTap.cs` records
    `DoTick/<Type.Method>` per IOEntity (net id tag; AutoTurret excluded); ours `rand::jitter`
    (IO graph + `entity::invoke_handler`). Pinned only when the entity's net id equals vanilla's.
  - IndustrialCrafter (rsf-io `crafter`, server `io/industrial/`), `inventory.givebp`.
  - IndustrialStorageAdaptor: passthrough, RequestSort/SortQueue/ApplySorting (no Name mode),
    settings RPC + save/load; `item::sort` = .NET introsort.
  - Placement parents setSocketParent deployables to SupportsChildDeployables targets
    (workbench, boxes, ovens, …; `farming::parent::supports_child_deployables`).
  - Item.CanStack's blueprint-target check; loot deposit without a slot takes the first free slot
    the container accepts (crafter's blueprint slots 0–3).

## Repro (vanilla `BOTFARM_REPRO_RUN=repro-io25`, install 26139947-io, port 29315)

`up --server-dir /srv/agents/work/rust-builds/26139947-io --port 29315 --probes data/probes-io.toml`.
Scripts teleport themselves; run with `--reset`. The tap must be rebuilt + vanilla restarted
after a JitterTap change.

| script | actions | state | note |
|---|---|---|---|
| io-jitter (new) | 0/26 | battery, light, strobe equal | every DoTick draw "pin" |
| io-crafter (new) | 1/41 (doplace, pre-existing) | crafter slots/bps equal; vanilla 8 crafts, ours 6 | CheckCraft jitter unpinned: ours' crafter net id is 3 below vanilla's |
| io-adaptor-sort (new) | 1/50 (doplace, pre-existing) | box sorted order equal, adaptor equal | |

Leftover diffs are background (balloon, animals, car modules, player temps).

## Next goals (in order)

1. IndustrialConveyor `RunConveyor` (IndustrialConveyor.cs 518–1010: transfers up to
   MaxStackSizePerMove 60, filters, Filter Pass/Fail outputs, `RPC_ChangeFilters`,
   `OnIndustrialNetworkChanged`); the SvSwitch/filter RPCs exist in deployable/electric/controls.rs.
   Live-check with a box → conveyor → box repro like io-adaptor-sort.
2. Storage adaptor Name sort (`adaptor_sort.rs` TODO): `Translate.GetServerTranslation` per
   `translateLanguage` + `string.Compare(InvariantCultureIgnoreCase)`.
3. Smaller IO classes: list below.
4. ElevatorStatic: bigmap has it only in the deep-sea floating cities (children.json
   deepsea_floatingcity1–4); port the class (ElevatorStatic.cs, 351 lines) and repro there
   (`beside elevator.static` with deep sea open).

## Open

- Net id gap (assigned to tool1): in io-crafter (crafter vanilla 33169, ours 33166; ids after it re-align): not a
  give-time held entity gap (item_create / held_parent already create them as vanilla). Vanilla
  took 33166–33168 for world activity in the window (33166 a body, 33168 `keycard.entity`, a
  monument keycard spawn ours doesn't make then), so a DoPlace entity right after gets a lower id
  in ours and its id-tagged DoTick pins miss. Fix candidates: pin DoPlace ids like `spawn_ids`, or
  map draw tags through the idmap. Separately, ours' end save lacks held entities of items in
  leftover containers (rock/torch/hatchet/wiretool/bandage `.entity`, ids from before the window).
- `doplace` of a last 1-stack item: ours destroys `building_planner.entity` twice (baseline too).
- Verify `ClientUpdateCraftTimeRemaining` args (TimeUntilWithDuration serialization unknown; the
  RPC never showed in the tap — check its send condition).
- io-jitter not rerun on the merged tree (its capture was overwritten; needs a live run).
- StrobeLight: vanilla runs SelfDamage twice at enable (consecutive frames), ours once.
- Goal-3 leftovers: see io31 § Open.

## Installs

- None pending (io27's extra.json is installed). Rebuild the tap for installs that should record
  DoTick jitter.

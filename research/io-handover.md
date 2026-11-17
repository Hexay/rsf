# Electricity handover (fix-io20)

Branch `fix-io20` (worktree `/srv/agents/work/rf-io6`) = fix-io19 8ddc3647 (master 2bcc8aad in) +
the commits below. IO ports: `cargo test -p rsf-io --test vectors --test prefab`; IO world check:
`RSF_IO_WORLD=<vanilla server.log> task io:world`. Docs: docs/server/DEPLOYABLES.md § IO graph
and § Elevator, docs/server/PARENTING.md, docs/server/TURRETS.md § Player turrets: brain.
Earlier work: git history of this file.

## Done (fix-io20)

1. Elevator ride 1's missing third lift `update` (repro-io19 r4): vanilla runs ClearBusy /
   ClearDirection in InvokeHandler.LateUpdate. Ride 1's ClearBusy fell due in the frame of the
   player's 8 Hz update (probe: ClearBusy 2.5 ms after that frame's send), so its update went out
   one slot later; ours ran timers early in the frame. `Invoke::late` now covers
   `Deployable(Elevator(_))`. The offline rerun of r4 still differs: ours' derived 240 fps grid
   has a frame between the due time (T+0.800) and the pinned update slot (T+0.806 in ours'
   clock) that vanilla did not, so ClearBusy still lands before the slot. That is the replay's
   frame/phase precision (phases.rs reads the slot phase ±2 ms), not a port gap.
2. The lift's triggers (`deployable/elevator/triggers.rs`): CrushTrigger (on while moving below
   the top floor, 1200 BluntTrauma every 4 s, centre-below + LOS checks), VehicleTrigger →
   `CanMove` (truth `vehicleWhitelist`; `ElevatorLift*` now keep raw fields). Lift Hurt and
   AdminKill go to the owner floor. `ConstructionSocket_Elevator.CanConnectToEntity` (MaxFloor
   from building data = 10, 2 × 0.5 × 2 Construction box) in DoPlacement.
3. IO kinds: Chandelier, StringLights, ChristmasLights, Fridge, AudioVisualisationEntityLight,
   DiscoFloor, LaserLight as `Kind::Plain` (consumption-only classes); SmartSwitch = `Kind::Switch`.
4. `rsf-assets-scan --prefab` prints BoxCollider fields (trigger sizes).

## Repro (vanilla `BOTFARM_REPRO_RUN=repro-io21`, install 26139947-io, port 29315; down)

- r1 `data/repro/elevator-crush.txt` (new): the lift called down onto the bot kills it on both
  (the bot's end-of-window `global.respawn` is action #31, equal): 0/32 differ.
- r2 `data/repro/elevator.txt` (`--reset`): 1/32 differ. #31 has two extra `destroy frog` on
  ours, sent before the button effect, so before the RPC ran and not from the crush trigger (the
  lift was idle). This is frog lifecycle, not IO. The lift updates match. State: 7959 equal,
  4 differ (balloon, player metersWalked/temperature ulps).

## Regress

`replay regress run siege-wire-s1 siege-wire-s3 world-paint quarry-run build2-portal clocks-s5
mutate-r1 parent-balloon -j 2`: 8 pass, 0 fail. No Regress-Accept needed.

## Open (next)

- IO classes still without a Kind, by size (survey of the decompile, this session):
  small: StrobeLight (slots 0/1/2 → SetStrobe, speed flags R9–R11, `InvokeRandomized(SelfDamage)`),
  SpookySpeaker (slot 0 on / 1 off, `InvokeRandomized(SendPlaySound)`, DelayedOff 7200 s),
  PressurePad (BaseDetector trigger; Reserved3 pulse 0.5 s, passthrough max(2, base)),
  PoweredWaterPurifier (PowerDrain, ConvertWater invokes), DigitalClock (On = R8, passthrough
  only while ringing; alarms need a TOD OnMinute hook + RPC_SetAlarms + Save/Load);
  medium: LaserDetector, StorageMonitor, TeslaCoil, FogMachine/SnowMachine, NeonSign,
  FluidSwitch, IndustrialStorageAdaptor; large: IndustrialConveyor, IndustrialCrafter.
  Gotcha: `entity::invoke_handler::invoke_randomized` runs only under lockstep; a non-lockstep
  repeating timer needs its own `Invoke` kind. `rsf-io/src/kind.rs` is at the 300-line limit:
  move `of_type` out before adding variants.
- Fridge's IFoodSpoilModifier (powered → `PoweredFoodSpoilageRateMultiplier`, sets Refrigerated +
  InRefrigeratedContainer): `clocks/spoil.rs` treats every container as none.
- AudioVisualisationEntity / ConnectedSpeaker: R8-rising `Client_PlayAudioFrom` to an upstream
  audio source (boombox) not ported.
- Gearbox clan score: needs `BasePlayer.AddClanScore` → `ClanManager.AddScore` →
  `LocalClanDatabase.AddScore` + `Clan.GetScoreForEvent` (none ported; clans area). Call site:
  `ItemRestrictedWheelSwitch.OnItemAddedOrRemoved` (removed item, rotator set), `io/fuse.rs:120`.
- ElevatorStatic; `ConstructionSocket_Elevator.CanConnect`'s OBB (stability is physics-free).

## Install at merge

- No truth changes.

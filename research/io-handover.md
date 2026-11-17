# Electricity handover (fix-io21)

Branch `fix-io21` (worktree `/srv/agents/work/rf-io6`) = fix-io20 296842c3 + origin/fix-events26-pin
(merge c1cb8341, batch 8) + the commits below. IO ports: `cargo test -p rsf-io --test vectors
--test prefab`; IO world check: `RSF_IO_WORLD=<vanilla server.log> task io:world`. Docs:
docs/server/DEPLOYABLES.md § IO graph and § Elevator, docs/server/PARENTING.md,
docs/server/TURRETS.md § Player turrets: brain. Earlier work: git history of this file.

## Done (fix-io21)

1. Merge with fix-events26-pin: `Invoke::late` keeps Elevator and Hunt timers; RAW_FIELD_TYPES is
   the union (16).
2. io20's crush-trigger order + dead-player rule re-verified: offline rerun of repro-io21 r1
   (`data/repro/elevator-crush.txt`) 0/32 differ, state unchanged (11 differ, none the lift).
3. `rsf-io/src/kind.rs` → `kind/{mod,state,types}.rs` (enum + impls / state structs / `of_type`).
4. New kinds: PressurePad (`pad.rs`, root; server `io/detector.rs` box trigger from the bundle),
   SpookySpeaker (`spooky.rs`), StrobeLight (`strobe.rs`); RPCs in `electric/lights.rs`, host
   requests in `io/mod.rs`. DEPLOYABLES.md § IO graph has the rules.
5. IFoodSpoilModifier (`clocks/refrigeration.rs`): powered Fridge / VendingMachine multiplier,
   InRefrigeratedContainer, refrigeratedSeconds.

## Repro (vanilla `BOTFARM_REPRO_RUN=repro-io22`, install 26139947-io, port 29315; down)

Up: `repro up --server-dir /srv/agents/work/rust-builds/26139947-io --port 29315 --world bigmap
--probes data/probes-io.toml` (147 s; probes-io.toml now has the pad/strobe/speaker fns).

- r1 `data/repro/io-small.txt` (new): pad → strobe, speaker and powered fridge with apples;
  2/35 differ. State: every IO entity equal (strobe health after SelfDamage, fridge items);
  13 differ are frogs/cows/balloon/research-table ulps. #12: missing
  `client_receivevalidmissionstates` at the join (missions, not IO). #34: one `PlaySpookySound`
  missing — vanilla's repeats came at +11.1/+6.1/+6.3 s (probe), InvokeRandomized jitter from
  vanilla's Random; a non-lockstep replay draws ours' own stream (DEPLOYABLES.md § IO graph,
  invoke jitter), so not a port gap.

## Regress

`replay regress run siege-wire-s1 siege-wire-s3 parent-balloon clocks-s5 hurt-fire-s33 -j 2`:
5 pass on c1cb8341 and on b7b43d07 (siege-wire-s1 better: 56 < 57). No Regress-Accept needed.

## Open (next)

- IO classes still without a Kind: PoweredWaterPurifier (needs the WaterPurifier liquid
  conversion, none ported), DigitalClock (alarms need a TOD OnMinute hook + RPC_SetAlarms +
  Save/Load); medium: LaserDetector (BaseDetector + TraceAll spherecast CanSee), StorageMonitor,
  TeslaCoil, FogMachine/SnowMachine power, NeonSign, FluidSwitch (liquid gravity source),
  IndustrialStorageAdaptor; large: IndustrialConveyor, IndustrialCrafter. VendingMachine has no
  IO kind (ConsumptionAmount = PowerConsumption 5): until it has, ours never powers one, so its
  0.1 spoil multiplier never applies.
- ElevatorStatic (monument lifts: elevator.static[.top|.office.top]): floors found by a 200 m
  TraceAll down on layer 18 triggers at Spawn / 1 s after load, Reserved8 always, R3 power pulse
  for 10 s on arrival, floorList/floorDisplay in Save. Not started.
- Spoiled swap at 0 (DeductTimeFromFoodItem) still not ported.
- AudioVisualisationEntity / ConnectedSpeaker: R8-rising `Client_PlayAudioFrom` not ported.
- Gearbox clan score: clans area (`io/fuse.rs:120`). Elevator first-ride 1/32: replay grid phase.

## Install at merge

- No truth changes.

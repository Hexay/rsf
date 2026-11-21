# Electricity / IO port handover

Worktree convention rf-io<N> (last: /srv/agents/work/rf-io6, out/ symlinked); branch fix-io<N> from origin/master.
Goal: electricity (`data/systems.toml` "electricity": IOEntity+, WireTool, ElectricBattery+) identical to vanilla
26139947. Facts: docs/server/DEPLOYABLES.md § IO graph; RCON parsing: docs/server/ADMIN.md § WebRCON.
History (io11 … io16, fix-io11 … fix-io42, all landed): `git log -p -- research/io-handover.md`.

## Start here

- The hunt line stopped 2026-11-21 (user). Work comes from `task port:queue -- electricity --ready`
  (callees first; ready steps ranked by `waits`, `--top n`); full order `task port:queue -- electricity`
  (tools/rsre/README.md § queue). AI, vehicles and electricity go first.
- Hunt divergences only for a regress entry that blocks the merge wave.
- Each branch starts from origin/master (never the last fix branch), bigger branches, batched merge waves.
- Progress = `porttags progress --merges`.
- Breadth pass (fix-port-electricity, 2026-11-21): the electricity owner's queue is empty (109 ported,
  unwired). Engine callees are `rsf_io::host::Host` methods (Env's supertrait, all defaulted: the
  server's `ServerEnv` keeps the defaults until wired); ModularCarGarage's car side is
  `garage::GarageEnv`. New modules: life, loads, saves, garage, remote, entities, syncvar, shared,
  items.
- Exact pass (fix-exact-io, 2026-11-21; playbook docs/server/EXACT-PASS.md): persistence wired per
  override (`io/save_class.rs`, `io/load_class.rs`, `spawn::load_proto`), life in `io/life.rs`, io
  vectors recaptured, TODO(exact) resolved. Open blockers: EXACT-PASS.md § Electricity blockers.

## Tools

- rsf-io ports: `cargo test -p rsf-io --test vectors --test prefab`; rsf-io vector dirs `data/vectors/io-*`.
- Server-bench vectors `data/vectors/server/<system>/`, filter `RSF_VECTORS=<Type[.Method]>` (PROBES.md § Vectors).
- IO world check: `RSF_IO_WORLD=<vanilla server.log> task io:world`.
- Vanilla capture (from the worktree root, background): `SYSTEM=<sys> PROBES=<probes.toml> FRAMES=auto PORT=29320
  SERVER_DIR=/srv/agents/work/rust-builds/26139947-io TAP_BIN=out/io13/tap-bin OUT=out/io15/<name>
  VEC_OUT=out/io15/<name>-vec [SAVE=<.sav>] tools/locked.sh vanilla sh tools/vectors-run.sh > out/io15/cap-<name>.log 2>&1`.
  Scenarios `data/scenarios/io-*.txt`, probes `data/vector-probes/io-*.toml`.
- Ours det run vs a vanilla det run (template: io-target-turret vs out/io41/tt3, pins out/io41/tt3-pins.json):
  `target/sim/rsf-server +rsf.map out/m2-26139947/proceduralmap.1000.12345.289.map +rsf.save …289.sav
  +rsf.lockstep 0.03125 +rsf.detfill <vanilla dir> +rsf.detids <vanilla dir> +rsf.pins <pins>
  +rsf.probes/+rsf.trace <probes.toml> +rsf.scenario <scenario> +rsf.persist <out>/end.sav`, then
  `target/sim/replay probes <out> --trace` and `replay statediff <vanilla>/det-end.sav <out>/end.sav --show <id>`.
  The full script was session scratchpad `io41/ours.sh` (tmpfs, may be gone): rebuild it from this line.
- Save round trip: `replay statediff <det-end.sav> --roundtrip` (scenario `io-saves.txt`).
- Mono number text/parse: `rsf_vectors::cs_format` (G7/G15/F/N) and `rsf_vectors::cs_parse`; use them for any
  client-visible float text or console parse.

## Live queue

0. Exact-pass blockers (EXACT-PASS.md § Electricity blockers): the garage, then Host methods. The 5 unreached
   Saves (now one tagged fn each in `io/save_class.rs`, adaptor.rs) and PressButton/TimerSwitch PostServerLoad
   have vectors (fix-capture: io-persist scenarios; capture recipe in data/vector-probes/server/io-persist.toml).
   An adaptor with sorting on (SaveSorting's write) is not captured: the scenario can't send a SortSettings RPC.
1. Live strobe check on ours: scenario `data/scenarios/io-strobe.txt`, vanilla out/io15/strobe. Ours' det run with
   `+rsf.trace` on `StrobeLight.SelfDamage`: expect two immediate SelfDamages at a generator-fed enable, one
   switch-fed (vectors `data/vectors/io-strobe` already pass).
2. RCON `Command::parse` (Newtonsoft 13; decompile out/io42/newtonsoft/): hex/octal number tokens and a bad
   `Ip`/`ConnectionId` field are not ported.
3. Fridge vector #78 (known): `vector/callees.rs` takes every depth-1 record, so the kill's re-entered
   DoServerDestroy cancel/CloseAllLooters join. Stop at the second depth-0 record; check no shim relies on two.
4. Unported IO classes the queue will surface: CoalingTower, WaterWell, ChargeUpIOEntity (airfield terminals),
   OrientableLight.SERVER_SetDir, Hopper item intake (needs ItemTrigger geometry via `rsf-assets-scan`),
   LiquidContainer host player-move gate and the vehicle-module `AllowWireConnections` exception.
5. SAM targets: heli/balloon IsValidSAMTarget need rigid-body sleep/kinematic (vehicle line); balloon inflation,
   parachute mountTime, drone control are `targets.rs` TODOs. Only MLRS rockets are targets today.
6. `vector::IoPort::ignored` drops FuelGenerator/SamSite inventory and ElectricOven (host-owned): no vectors there.
7. AND/XOR switch override vectors in io-devices/devices2/gearbox/hopper/kinetic/queues predate the
   2026-11-21 recapture (its scenarios didn't reach them); recapture when a scenario does.

Parked (hunt-era, one line each):
- ReactiveTarget turret hit points ~2 mm (board) / 2 cm (base) off: shot origin/aim cone, not the target.
- IndustrialConveyor strict-mode stop is a pin, inferred; a capture that hits strict mode is still wanted.
- Campfire WaterPurifier live check; FogMachine PostServerLoad (needs a restart scenario); other `clan.scorefor*`.
- io-crafter net id gap (DoPlace after vanilla world spawns; DoTick pins miss); tool1's.
- io-devices landmine hatchet hit: ours sends extra `signalfromserverex` + `takedamagehit` (traps/combat).
- `ClientUpdateCraftTimeRemaining` args unverified; io-jitter repro not rerun on the merged tree.
- PaddlingPool FilledUp unverified (bot can't move liquid); pool splash / OnInventoryDirty update.
- Repro replays armed 0 probe fns (`probe.fns.json` empty) in io31's replay build: unexamined.

## Gotchas

- Shims that kill inside a traced call must flush the trace first (`fridge_vector::do_server_destroy`).
- `rsf.end` flushes probe.jsonl/trace.jsonl; a scenario run without it ends with both empty.
- A probe's `like` overwrites its own `roots` (ProbeConfig.cs): put roots on the source.
- Extract broadcast vectors with `PER_SHAPE=8`: the default 2 drops same-shape calls (forced flow rate).
- `data/vector-probes/server/tank.toml` and `server/fridge.toml` are hand-edited: keep their DoServerDestroy state.
- Restored catchers skip ServerInit's AddResource(1); a live snapshot skips PostServerLoad (`SpawnPins::live_save`).
- `generator.small` is an ElectricGenerator, not a ContainerIOEntity.
- Fresh-boot det runs need `+rsf.lockstep`; distrust a run without the `lockstep: start frame` line.
- Rebuild the tap (and restart vanilla) after a JitterTap change.
- `repro down`/`up` restarts run numbering at r1 under the same run name: move old run dirs aside.
- Vanilla's IOEntity.Init draw stays on `io.rng` (no census site); lending a shared draw takes another site's.

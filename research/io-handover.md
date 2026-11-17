# Electricity handover (fix-io19)

Branch `fix-io19` (worktree `/srv/agents/work/rf-io6`) = fix-io18 dfff558d + origin/master
a25a56a2 (io15, events23, plugins22, npc24) + the commits below. IO ports:
`cargo test -p rsf-io --test vectors --test prefab`; IO world check:
`RSF_IO_WORLD=<vanilla server.log> task io:world`. Docs: docs/server/DEPLOYABLES.md § IO graph
and § Elevator, docs/server/PARENTING.md, docs/server/TURRETS.md § Player turrets: brain.
Earlier work: git history of this file.

## Done (fix-io19)

1. Elevator lift ride (`parent/trigger.rs`, `parent/checks.rs`, `deployable/elevator/`):
   - `ForceUpdateTriggers` (teleport) now also enters newly overlapped parent triggers: a
     teleport onto the lift parents at once (vanilla's next tick is in lift space; ours rejected
     it and sent `forcepositiontoparentoffset`).
   - The flap: the floor below's `elevator_shaft_top` colliders (top cap across the shaft) were
     always on; vanilla's `EntityFlag_Toggle` keeps them only on the top floor (Reserved1), and
     the shaft section's MeshCollider off while Busy (`elevator/colliders.rs`, built through
     `entity::colliders` with a part filter). Found with `rsf-assets-scan --prefab … ` (now prints
     GameObject path ids, which UnityEvent targets `@0:<id>` name).
   - `TriggerParentElevator.IgnoreParentEntityColliders` on the virtual `IsClipping` path
     (enter / FindSuitableParent); RunOnTick's batched path keeps the base test (vanilla's job).
   - Lift: colliders follow the tween; `syncPosition` tick (EntityPosition) instead of a full
     update per frame; replay no longer `vehicle_tracks`-pins a deployed elevator's lift.
2. Sprinkler: `rsf-physics coast` lists sea spots whose dry ground is clear of every
   Prevent_Building volume. Bigmap has none with dry ground 6 m off (all Harbor / Ferry
   Terminal), so `wet` takes `[dry]`; `data/repro/sprinkler.txt` uses (654, -240) dry 10.

## Repro status (vanilla `BOTFARM_REPRO_RUN=repro-io19`, install 26139947-io, port 29315; down)

Up: `repro up --server-dir /srv/agents/work/rust-builds/26139947-io --port 29315 --world bigmap
--probes data/probes-io.toml` (107 s).
- elevator: offline rerun of repro-io16 r5 0/32 differ (was 3). Live r4: 1/32 — ride 1 (down,
  first after the teleport) vanilla sends 3 lift `update`s, ours 2 (vanilla ClearBusy +0.806 s,
  ClearDirection +0.7 s); ride 2 equal. Not found yet: trace ours' sends with a temporary
  `#[component(on_insert = …)]` hook on `NetworkDirty` (backtrace, filter `rsf-server/src/`
  lines: inlining hides symbols) and compare with vanilla's.
- sprinkler r1–r3: pump, generator wire and hose connect on both, 0 differ, entity state equal.
  No planter: within `server.sprinklerRadius` the ground is sea or too steep on both servers.
- igniter r5: 0/29 differ; the `updateloot` extra of io18 did not come back.

## Regress (io18's player-turret targeting + wire refusal, with io19)

42 entries whose coverage has `AutoTurret.AddNearbyTurrets`, `AutoTurret.Load` or `WireTool.*`,
plus siege-wire-s2/s3 and parent-balloon: `replay regress run <names> -j 2` on fix-io19 (before
the batch-5 merge): 42 pass, 0 fail, 0 changed. No accepts needed.

## Open (next)

- Elevator ride 1's missing lift update (above); the hurt trigger, VehicleTrigger, MaxFloor/OBB.
- IO classes without a Kind (truth entities.json, IOEntity chain): Chandelier, StrobeLight,
  StringLights, ChristmasLights, NeonSign, DigitalClock, SpookySpeaker, TeslaCoil, FogMachine,
  SnowMachine, LaserLight/DiscoFloor/AudioVisualisationEntityLight, PressurePad, LaserDetector,
  SmartSwitch/SmartAlarm/StorageMonitor, Fridge, WaterPurifier(s), FluidSwitch, industrial set.
- Clan score of the gearbox rotator (`AddClanScore`): not started.
- Gotchas: `wait 3000` after `clear 20`; `wire` approaches both ends (the input last: a pump in
  the sea puts the bot's eyes there); DoPlace needs eyes ≤ maxplaceDistance + 1 m and above the
  socket surface (LOS); `flat` needs ground > 3 m, none near bigmap's clear coast.

## Install at merge

- No truth changes.

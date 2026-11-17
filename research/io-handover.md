# Electricity handover (fix-io18)

Branch `fix-io18` (worktree `/srv/agents/work/rf-io6`) = fix-io17 e9bc1eab + the commit below
(merge origin/master once fix-io15 0177c99a is on it; it was not on 2026-11-17). IO ports:
`cargo test -p rsf-io --test vectors --test prefab`; IO world check:
`RSF_IO_WORLD=<vanilla server.log> task io:world`. Docs: docs/server/DEPLOYABLES.md § IO graph,
docs/server/TURRETS.md § Player turrets: brain. Earlier work: git history of this file.

## Done (fix-io18)

1. Player turret targeting on replays (`autoturret/replay.rs`, TURRETS.md): the brain runs beside
   the recorded idle ticks. turret-power now equal to vanilla (targetacquired, aimDir).
2. `GlobalPowerCounter` starts at 1 (rsf-io `turret.rs`): a spawned turret's `powerOrder`;
   AutoTurret.Save writes `rcEntity` on disk (identifier/password "").
3. `WireTool.CanPlayerUseWires`: the eyes' Prevent_Building overlap (map + entity colliders;
   `IgnoreWireCheck` tags and `TriggerMonumentIOArea` not baked). Vanilla refused the sprinkler
   repro's wires at a lighthouse; ours connected. Debug line names the volume's monument.
4. Bot: `respawn` waits for the new life before `wake` (a joined-dead bot stayed asleep, so every
   tick holstered: the elevator's "not the active item" on both servers). `wet` verb (REPRO.md).
5. `data/probes-io.toml`: AutoTurret SetTarget/SetIsOnline/OfflineTick/TargetTick/ObjectVisible.

## Repro status (vanilla `BOTFARM_REPRO_RUN=repro-io16`, install 26139947-io, port 29315; down)

Up: `repro up --server-dir /srv/agents/work/rust-builds/26139947-io --port 29315 --world bigmap
--probes data/probes-io.toml` (94 s warm).
- turret-power r1 (offline rerun with this branch): 1/28 — an NPC sentry's extra targetlost +
  firegun at #20 (preexisting, not looked at); turret state equal.
- elevator r5: both floors placed (boxes as stands), lift RPCs run; 3/32 differ, all the lift
  ride: (a) ours' AntiHack rejects the tick after `teleportpos` onto the lift and sends
  `forcepositiontoparentoffset` (vanilla none); (b) ours' parent flaps lift↔none while it moves
  (TriggerParent on the moving lift) and sends an extra lift `update`; (c) so the second
  `Server_RaiseLowerFloor` fails ours' `IsVisible(3.0)`. Lift parenting = next.
- sprinkler r6–r9: the `wet` spots found (-510,244 lighthouse; -682,-412 lighthouse; 736,-386 and
  634,130 harbor) are Prevent_Building: both servers refuse the wires, states equal. Needs a coast
  spot outside monuments (give `wet` a larger inland offset or a spot list), then the hose.
- igniter: `moveitem` extra `updateloot` (furnace fill): ours' `PlayerLoot.MarkDirty` 0.1 s
  invoke sends where vanilla's does not; check `SendUpdate`'s early outs vs the bot's loot end.

## Open (next)

- Elevator lift ride (above); then the hurt trigger, VehicleTrigger, MaxFloor/OBB checks.
- IO classes without a Kind (truth entities.json, IOEntity chain): Chandelier, StrobeLight,
  StringLights, ChristmasLights, NeonSign, DigitalClock, SpookySpeaker, TeslaCoil, FogMachine,
  SnowMachine, LaserLight/DiscoFloor/AudioVisualisationEntityLight, PressurePad, LaserDetector,
  SmartSwitch/SmartAlarm/StorageMonitor, Fridge, WaterPurifier(s), FluidSwitch, industrial set.
- Clan score of the gearbox rotator (`AddClanScore`): not started.
- Gotchas: `wait 3000` after `clear 20`; `wire` approaches both ends (the input last: a pump in
  the sea puts the bot's eyes there); DoPlace needs eyes ≤ maxplaceDistance + 1 m and above the
  socket surface (LOS).

## Install at merge

- No truth changes.

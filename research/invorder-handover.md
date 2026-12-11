# fix-invorder handover (2026-12-11)

Task (main): det-q-mount / det-q-presence part at frame 4: vanilla's next DoTick draw is
VehicleVendor 1305's NPCPlayer.TickMovement, ours' an AutoTurret.SendAimDir. Close the
start-list gap vs vanilla, in slices.

## Cause

- The order logic already matches: both sides sort the start list canonically (tools/tap
  InvokeOrder.cs = determinism/start_list.rs), and both swap-remove (Facepunch ListDictionary
  `RemoveUnordered` = `Vec::swap_remove`). The census `InvokeOrder` reorder is a world-test
  crutch (io_world, event_world); det never installs it, and shouldn't.
- The start list's contents differ (det-q-mount: vanilla 342 rows at frame 0, ours 233). A
  removal swaps the list's last row into the hole, so missing rows (holes or tail) put the same
  invokes in another order: vanilla's frame-2 one-shots (17 MonumentBlocker
  SendPackedSyncVarQueue at 184-200) pull VehicleVendor's tail rows (330-338) to 192/193/198.

## Slice 1 (this push)

- monument_blocker.rs `server_init`: SaveRestore runs Spawn before Load, so a loaded blocker's
  HealthSync is still the fresh object's 0 at ServerInit: every blocker queues its send.
- sim/mod.rs: under lockstep the boot queue opens before the save loads, so every InvokeHandler
  invoke the load registers (vendor map markers' TryUpdatePosition, NPC rows ours' load runs)
  reaches the start list through `boot_queue::take`, as vanilla's list has them. TABLE rows
  of the same key win (take skips keys the list has).
- determinism/place.rs `sender_type`: PlayerInventory's invokes sort under `PlayerInventory`
  (the component), as Buoyancy's already did.
- det-q-mount: prefix 4 -> 6; start rows 233 -> 274.

## Open (next slices), det-q-mount frame-0 rows still missing (vanilla / ours)

- frame-6 blocker: RadiationSphere 4707's place. Vanilla's Where is `/oil_rig_radiation@…`, ours
  `/assets/…/oil_rig_radiation.prefab@…`, so its phase differs. Cause: `PrefabPool.Pop` keeps a
  pooled GameObject's name, so the save's CreateEntity reuses the killed scene sphere with its
  scene name (GameManager.Instantiate renames only a fresh Instantiate).
- NPC rows of loaded shopkeepers / mission providers (4 each): UpdateNetworkGroup (TransformChanged
  → TryScheduleUpdateNetworkGroup), ScheduledDeath (StartSleeping in a safe zone), EquipTest
  and ServerThink_Internal (NPCPlayer.ServerInit, not run on ours' load path).
- BaseProjectile.DelayedModSetup x7, DroppedItemContainer (NPT x2, RemoveMe x2), Buoyancy x2,
  Climate.CheckRainGracePeriod, DynamicNavMesh.FinishBuildingNavmesh, ElevatorStatic x7,
  EventSchedule x6, EventScheduleWipeOffset x2, JunkPileWater KillIfOnSleepingBag/TimeOut x8
  each, MissionPoint.DropToGround x6, PowergridManager.ServerTick, RelationshipManager x2,
  VendingMachine.FullUpdate x3.
- Regenerate: the det-q-mount run with `RUST_LOG=warn,lockstep=debug` logs `start invoke`
  rows; diff (method, type) counts against det-invokes.txt frame 0.

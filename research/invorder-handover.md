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

## Slice 2 (fix-invorder2)

- entity/map_entities.rs: a loaded world's kept map entities (DisableSave: sirens, alarms, oil
  rig radiation spheres) are still the scene's GameObjects, so they keep the scene name
  (`SceneFields.go_path` from the mapspawn dump by key, as `map_spawn::spawn_fresh`). Fixes
  RadiationSphere's start-list place, so its phase. det-q-mount: prefix 6 -> 11.

## Slice 3 (fix-invorder3)

- spawn_group/npc.rs `restored_server_init`: NPCPlayer.ServerInit's invokes (ServerThink_Internal,
  EquipTest, TickMovement) on a restored NPC record (lifecycle::init_restored).
- deployable/display/vending_load.rs: Load after Spawn, so the save's items dirty the inventory:
  VendingMachine.OnInventoryDirty → `Invoke(FullUpdate, 0.2)`.
- entity/respawn.rs `loaded_sleeper_scheduled_death`: BasePlayer.Load(fromDisk)'s StartSleeping
  safe-zone part (bounds while loading, 4 × sleeperhostiledelay). Action cadence only.
- det-q-mount: prefix stays 11 (rows 279 -> 289); the frame-11 parting is now the list tail.

## Slice 4 (fix-invorder4, merges fix-speed-invdump 66012f5bf)

- guns/magazine.rs `invoke_delayed_mod_setup`: BaseProjectile.ServerInit's
  `Invoke(DelayedModSetup, 0.1)`, from lifecycle::server_init and entity/held.rs (an NPC's
  held weapon never reaches rehydrate::held). Action is cadence only (TODO(exact)).
- notify/contacts.rs `server_init`: RelationshipManager.ServerInit's UpdateReputations /
  SendRelationships InvokeRepeating under lockstep's handler (frame() keeps its own clock
  only without an InvokeHandler); run via entity/invoke_actions.rs.
- spawn_group/junk.rs: a restored pile's StartTimeout (TimeOut, CheckEmpty) then Spawn's
  KillIfOnSleepingBag. Their load-time draws come from vanilla's frame-0 list
  (`census::start_dues`, det-invokes.txt beside det-input.bin): TODO(exact) fix-loadstream.
- deployable/elevator: the four elevator timers run on lockstep's handler (ctx::invoke), so
  PostServerLoad's UpdateFloorPositions is on the start list.
- entity/position_net.rs `loaded_npc_first_tick`: a loaded NPC's boot-frame first tick
  (`hasChanged` starts set) → TryScheduleUpdateNetworkGroup, after the load's per-record
  UpdateNetworkGroup (which clears isCalling: before it, ours re-added the invoke at frame 1).
- item_physics/net_position.rs `handler_tick`: under lockstep a physics body's
  NetworkPositionTick runs from its handler row (ours' clock skips it) and its group update is
  a handler invoke. Vanilla appends ElevatorLiftStatic/crane-container UpdateNetworkGroup at
  frame 1; without it the frame-2 sync-var holes took the wrong tail rows (frame-8 parting).
- det-q-mount and det-q-presence: prefix 4 -> 32; frames 1-12 match vanilla on every shared row.
- Live-only movers are gated on `determinism::lockstep_on`: contacts' handler invokes,
  DelayedModSetup, elevator timers (`lift::schedule`/`cancel`), junk start invokes.
- Slice 3's load-time vending FullUpdate (ItemContainer.Load → Insert → MarkDirty → onDirty →
  VendingMachine.OnInventoryDirty) is skipped on a running server's save (`live_save`): vanilla
  loaded long before the window, so its marker caches are older (ai12-hunt's 9 marker snapshots
  now match vanilla's tap after the uid). Without the skip the late FullUpdate rebuilt them with
  ours' marker Transform rotation (y 146.24; vanilla's is identity): open, latent.

## Open, det-q-mount frame-0 rows still missing (by (method, id))

- Climate.CheckRainGracePeriod, EventSchedule / EventScheduleWipeOffset.RunSchedule x8,
  PowergridManager.ServerTick (repeat 0): run on ours' own clocks (metabolism/rain_grace.rs,
  events/schedule.rs, io/grid.rs); senders are non-networked (spawn_group::boot_invokes'
  pattern). Repeating, unremoved: they don't move other rows.
- Gap: MissionPoint.DropToGround x6 (0.5 s one-shots, removed at frame 16): notify/
  mission_point_port.rs is unwired; no mission points in ours' world.
- Gap: DynamicNavMesh.FinishBuildingNavmesh: not ported.
- Dues: DroppedItemContainer.RemoveMe x2 (vanilla 30, ours 1200/2400), Buoyancy.CheckSleepState.
- Free-clock worlds (`start::boot_world` installs the handler too): `net_position::handler_runs`
  is lockstep-only. Driving their bodies' ticks from the handler as vanilla does moved 129 live
  entries' sends (22f049d22's live A/B); judge it on its own live A/B.
- Vanilla's mid-run adds aren't logged without det-invokereg.txt: infer them from which rows
  later run out of a removed one-shot's slot (the tail order).
- Regenerate: run the entry with `RSF_REGRESS_SERVER="+rsf.detinvokes <file> +rsf.detinvokes.all 1"`
  (the runner's own +rsf.randlog must stay), then diff frame 0 (method, id) and per-frame
  index moves against det-invokes.txt.

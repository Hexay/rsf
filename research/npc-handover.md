# NPC / spawn parity handover

Worktree /srv/agents/work/rf-npc3 (out/ symlinked). Goal: identical to vanilla 26139947, world
state included; real ports only. Earlier checkpoints (fix-npc1 … fix-npc67: brains, navmesh,
tile builds, door gates, fresh boot, start list, timer families): research/npc-handover-1.md.
Brain state, oracle, harness gotchas: docs/server/AI.md § Gen1 NPC brains, docs/server/NPCS.md.

## Tools

- Det A/B on the m2 save, scenario supply-timers (vanilla out/npc55/vsup2):
  `bash tmp-npc68/sup.sh <name> [pins]` from the worktree root. Ours = `tmp-npc53/ours-fresh.sh out/npc68/<name> 20 +rsf.pins out/npc68/pins-vsup2.json
  +rsf.save out/m2-26139947/proceduralmap.1000.12345.289.sav +rsf.lockstep 0.03125
  +rsf.detfill out/npc55/vsup2 +rsf.scenario out/npc55/supply-timers.txt`, then
  `target/sim/replay spawndiff out/npc55/vsup2 out/npc68/<name>`. LOG adds
  `rsf_server::invoke=trace` ("invoke add" lines). Without `+rsf.save` ours boots fresh.
- Pins of a vanilla det boot: `replay bootpins <dir> <out> [sites]` (marks `boot`, see § fix-npc68).
  out/npc68/pins-vsup2.json = npc55's file + `"boot": true`.
- tmp-npc68/ (untracked): `bootids.py` (boot uid takes by id, both sides), `ung.py`
  (UpdateNetworkGroup adds by id: det-invokereg 'a' rows vs ours' trace), `ungtype.py` (same per
  prefab). tmp-npc55/{ab3.sh,fresh.sh,guard.sh,under.py,idgap.py} (handover-1 § fix-npc55).
- Guard: 10 entries, `-j 2`, binary directly (coordinator: not 16).

## Live queue

fix-npc68 landed (batch 220). fix-npc69 did item 8 only (see § fix-npc69); items 1–7 are open, in order.

1. f32 3775 divergence (sg6.diff): vanilla's LootContainer.GenerateScrap scrap item, then ItemModEntity
   entities (salvaged_sword.entity 3800, binocular.entity 3821) are missing, and ours has pickaxe
   entities instead. Takes 1359/2350, kills 51/55. Start with `replay spawndiff` + `bootids.py … 3760 3830 32`.
2. UpdateNetworkGroup movement gap (`ungtype.py out/npc55/vsup2 out/npc68/sg6 out/npc68/sg6/server.log`):
   ScientistNPC2 41/290, ScientistNPC 12/165, RHIB 3/36, cargo plane 0/26, SupplyDrop 0/9, idle
   vehicles' re-adds (vanilla's rigid bodies jitter every 5 s: Bike 1/6, cars 1/3). Vanilla re-adds
   while a sender moves. Ours' senders don't move there: RHIB BoatAI, crews parented to boats (Unity
   sets a child's hasChanged when its parent moves; ours compares the child's own pose), cargo plane
   on the handler, rigid-body settle. Fix the movement, and the adds follow.
3. Regress doesn't install the InvokeHandler, a coverage hole: every handler port (NPT body, timer
   families, removal timers) is measured only by det A/Bs. Worth fixing: a handler in window replays,
   or a selective-gate det A/B set.
4. Bench V5 (vehicles-vendor known.txt): in the vector bench the buyboat broadcast reaches no spawner
   (`entity::broadcast::vis_entities_collide` over the bench's physics finds no VehicleSpawner), so
   #63 and #65 stay known. Vanilla's spawn makes 3 draws: MotorRowboat.ServerInit, DecayEntity.ServerInit ×2.
5. hasChanged readers: shopkeepers' boot `BasePlayer.MovePosition` (vanilla adds their
   UpdateNetworkGroup at boot, due 5; ours at the first tick, due 5.094: find the boot caller);
   the BaseVehicle / DroppedItem / TimedExplosive `TransformChanged` overrides; WaterVolume.UpdateCachedTransform
   :212; MagnetSnap.FixedUpdate :18; `ValidBounds` / `OnInvalidPosition`. The vector Field
   `transform.hasChanged` still reads false (position_tick_vector.rs), and non-player NPT vectors still
   Err "other types not ported". position_net's fns are `vector = skip`: route non-players there once
   its state is settable.
6. Timer families onto lockstep's InvokeHandler: weapons/, liquid/, base/building/entity/item_physics,
   farming ProcessResources (one family per commit, a det A/B each).
7. Mic-stand place key (`determinism::place` child-hierarchy keys; handover-1 § fix-npc55 "Queued").
8. Done in fix-npc69 (SendGlobalNetworkUpdate). Left: its action is still cadence only
   (`GlobalNetworkHandler.TrySendNetworkUpdate`'s global entity data).

## fix-npc69 (base fix-npc68; origin/master merged)

- 22ebd4f4: `entity/global.rs` `spawn_finished`: Spawn's `Invoke(SendGlobalNetworkUpdate, 0)`,
  queued at ours' end of Spawn (`send_network_update_immediate`) for senders noted in
  `InvokeHandler::spawning` (pushed by `networkable_added` while the handler exists, dropped on
  removal). Boot spawns predate the handler (vanilla runs them during load). `held::spawn_as` now
  ends with SNUI (it had none: held entities and weapon mods got no add).
- A/B out/npc68/sg8 vs sg6 (vanilla vsup2, both runs reach t=19 in 20 s wall): ours 0 → 435 adds
  vs vanilla 438. Every post-start spawn of ours gets exactly one. Per-prefab gaps (molotov, f1,
  loot barrels) are the spawn-set divergence of item 1. spawndiff unchanged. Filtered regress 10/10
  PASS (no handler in regress, so only the held SNUI is visible there).
- tmp-npc69/addtype.py `<vanilla dir> <ours dir> [method] [tmax]`: handler adds of one method per
  prefab and per t, post-start rows only. tmp-npc69/statepre.py: draw-state agreement, too coarse
  to show visit order (vanilla det-rand has no sender, vsup2 has no det-invokes.txt). A visit-order
  measure needs a capture with det-invokes.txt.

## fix-npc68 (base fix-npc67; origin/master merged)

- 33e4c379 + e53e0cbb + 294a2b6e (pushed 294a2b6e; batch 215 failed on vec-vendor#65, see below):
  boot id gap fixed. The restored shopkeepers' `NPCPlayer.EquipLoadout` drew from ours' sim stream
  (startup rolls its own draws, right for a window), so the 4th kit came out 2 items short and the pins'
  4 load-time calls went to the f32 NPCs. `SpawnPins::boot` (bootpins writes it; pins.toml [none]
  "boot"): the draws resource goes in before the restored records init. Restored players draw
  `BasePlayer.StartHealth` (`npc::spawn::restored_start_health`, a start_health call site;
  vanilla draws it at Spawn, Load then restores the health). sg5: boot ids equal through 3571.
  Old pins files lack the flag: regenerate.
- f84ad928: `Rust.Ai.Gen2.Nav.RustNavDoorGates.gatesEnabled` vector static (true), in doorflags.rs.
  It unmasked vec-vendor#65 (BroadcastEntityMessage "buyboat"): vanilla draws 3 (MotorRowboat.ServerInit,
  DecayEntity.ServerInit ×2 of the bought boat, vehicles-vendor det-rand f100), ours 0 (randlog empty:
  no spawn), the V5 cause #63 already lists. Added `# V5` known entry for #65.
- d9cd33b9: `entity/position_net.rs`: non-player `BaseEntity.NetworkPositionTick` body on lockstep's
  handlers (hasChanged = pose moved since the sender's last tick, ticksSinceStopped, TransformChanged →
  TryScheduleUpdateNetworkGroup = 5 s `BaseEntity.UpdateNetworkGroup` one-shot; state map on
  InvokeHandler, not a component). sg6: ours 0 → 114 adds (vanilla 602); every stationary prefab equals
  vanilla's count; bike due 5.09375 = vanilla. Regress has no handler: window replays unchanged.

## Install at merge

Still open from handover-1: fix-npc51 mapspawn.json, fix-npc39 colliders5 (dungeon cells),
fix-npc28 colliders5.root, npc24nav navtiles.jsonl, npc22 indnav.json, npc19 modvol.json,
npc17 doornav.json, npc14/npc12 truth stages: handover-1 § Install at merge (check which are
installed before acting).

## Gotchas

- A det A/B whose vanilla loaded a save needs `+rsf.save` (ours-fresh boots fresh without it).
- Det A/B pins come from the scenario's own vanilla run (`replay bootpins`).
- det-invokereg 'a' rows are queue adds at `t=`; ours' "invoke add" logs at ApplyAdds (a fixed-time
  handler's adds apply on InvokeHandler's next LateUpdate: compare dues, not t).
- A new component on NPCs/vehicles moves archetypes (query order): keep per-entity lockstep state on
  an existing resource.
- More: handover-1 § Gotchas, § Vanilla bugs kept.

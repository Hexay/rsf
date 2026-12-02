# fix-noclip handover (2026-12-02, devbox2)

## Result
The 9 "forcepositiontoparentoffset ours more" rows have no shared NoClip cause. AntiHack.TestNoClipping is
not wrong in any of them: each first extra force follows an entity ours keeps (or a mount ours never makes).
- **clocks3-loot-w7 — fixed.** Vanilla's `entid kill` of an entity.spawn'd BoatBuildingStation (34408)
  kills woodbox 34342 in its build area (`OnKilled` → `KillAllBoatBuildingEntities` →
  `GetDeployedEntities`, BoatBuildingStation.cs:754, :767, :1177); ours kept the box and NoClipped the bot
  walking through it. Ported in `deployable/boat_station.rs` (`on_killed`, hooked first in `kill::destroy`,
  as vanilla runs OnKilled before DoEntityDestroy). differ 55 → 32.
- **netids-containers-s30, wtimers-lootunsaved-s30, tapclock-loottags-s22 — not fixed (PoolTable).**
  `rpc_startsingleplayergame` (405074458) / `rpc_requestresetgame` (170667224) have no handler: vanilla
  spawns `pooltable.mountable`, mounts the player, and the reset dismounts via `ForcePositionTo`. The piano
  NoClip (netids, player 37304) is a different player from the forced one (37519). Size: the PoolTable
  game (PoolTable/PooltableMountable RPCs, spawn+mount, reset) — a separate port.
- **siege-wire-s4 — not fixed.** Ours' woodbox 33606 is a bot DoPlace at 10.7 s (vanilla's DoPlace RPC at
  tap t 1793734709.740, conn …1912); a modular_car_sleepingbag_campervan is then entity.spawn'd onto it
  (712.99) and killed (714.81). Ours keeps the box and NoClips 33063/24043 on it from 17.9 s; whether
  vanilla rejected the DoPlace or the car spawn/kill took the box is not settled (vanilla ids differ from
  ours; decode its Entities snapshots for prefab 1560881570 near (-579.4, 531.9)).
- **hackcrate-hackprogress #70, alloweditems-workbench-s39 #41/#42:** too_far loops after a console
  teleport / unmapped `doplace` targets; not NoClip, not investigated further.
- **ai8-hunt ProjectileHack (main's extra row) — fixed.** `BaseNPC2.AntiHackVelocity` is 10
  (Rust.Ai.Gen2/BaseNPC2.cs:252); ours returned 0 for every non-player, so the 2.64 m hit on bear 26204 failed
  `padding 2 + dt·velocity`. `entity::bounds::antihack_velocity` now has every constant override
  (PatrolHelicopter 100, BaseHelicopter/BasicCar 50, BaseBoat 25, Parachute 13.5, BaseSubmarine 10,
  CargoShip 8, CargoShipContainer 1, BaseMountable → parent's). differ 9 → 1. TODO(exact): speed-derived
  overrides (BaseNpc Stats.Speed, GetMaxForwardSpeed vehicles, PlayerBoat, RidableHorse, Drone) and a
  mounted player's seat velocity; `GetParentVelocity()` is not added (BasePlayer.cs:9364).

## Runs
- Filtered regress: out/regress/{clocks3-loot-w7,siege-wire-s4,ai8-hunt}/last-rf-noclip-1396364.
- Byte A/B: out/noclip/ab1 (log out/noclip/ab1.log), A = out/bin/e3f6a1f37…/replay, B = out/noclip/bin/replay-b1.
  232 entries: coverage.json (new probe fns) and det-spawns.jsonl (kill.rs call-site lines) differ
  everywhere; outputs moved in 16, every one PASS and none worse: ai9-bears 30→1, ai8-hunt 9→1,
  clocks3-loot-w7 55→32, vehicles-ramupdate 97→93, 11 entries −3 (clocks3-loot-w8, building-demolish-s1,
  inventory-openlootpanel, gather8-gaps-s11, hurt-chainsaw-s25, ids3-spoil, inv4-droplos-s21,
  items-woundsave-s40, rotport-canrotate-s36, vines-descend-s11), rtclocks2-contacts 70→69; siege-wire-s4
  81→81 but its station kill now destroys the area's two deployables before the station, as vanilla's
  (tap t 1793734732.539: 33752, 33751 mode 0, then 33755 Gib).
- Vanilla dump: data/repro/boatstation-area.txt on a 26139947 clone (port 29280; clone removed).

## Facts (path:range → fact)
- BoatBuildingStation.cs:754-787: OnKilled → (unless KilledDuringWheelFinish) FinishBuilding(), then
  KillAllBoatBuildingEntities: area BoatBuildingBlocks (mask 134217728) DieInstantly, then
  GetDeployedEntities() (mask 2097408, no padding) killed last to first, unparented only.
- BoatBuildingStation.cs:1246-1270: GetEntitiesInBuildArea = Vis.Entities(OBB(BuildArea.position,
  lossyScale + 2·padding, rotation)).
- Vanilla dump: BuildArea local pos (0, 2.2, -18.14), identity rotation, scale (18, 10.5, 33).
- AntiHack.cs:233-330: TestNoClipping mask 1503731969; IsColliderBlocking defers cast-checked owners
  (DecayEntity ≤ 5 s after timePlaced — set only by Planner, not entity.spawn).

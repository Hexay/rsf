# Player boat building: scope (build 26139947)

Status: scoped, not started (2026-11-22: BoatBuildingStation statics/grid/edit-mode breadth-ported,
unwired, in `deployable/small/boat_station_port.rs`). Vanilla paths are under `out/decomp/26139947/src/Assembly-CSharp/`;
ours are under `crates/rsf-server/src/`.

Today nobody can build a boat on ours. The station has no server logic. Hull placement fails
because `SocketKind::BoatBuildingNetting` never matches (`building/socket.rs:61`), and the
boat-block socket mod always answers "not contained" (`building/socket_mod.rs:150`).

## Vanilla flow

- **Station.** `boatbuildingstation.deployed` is a `DecayEntity`.
  - Placement: free socket, `placeOnWater`, `forceYToOceanLevel` (Construction.cs:270).
  - Limit: `max_bbs` = 1 per player (BoatBuildingStation.cs:237). `OnPlaced` gibs the
    player's oldest station (:392).
  - `ServerInit` enters edit mode (`On`). A static station snaps to ocean level + 0.57 (:338).
  - Every station is kept in a 2D grid (:362, :805).
- **Hulls.** `Socket_BoatBuildingNetting`: `TestTarget` returns `onTerrain`; yaw comes from the
  look ray, with optional normal alignment. Hulls are forced to ocean level + 0.5.
- **Socket mods:**
  - `SocketMod_BoatBuildingNettingPoint`: a 3 m ray down, mask 8388608, tag "BoatBuildingNetting".
  - `SocketMod_BoatBuildingNetting`: `Vis.Components<BoatBuildingNetting>` in a sphere.
  - `SocketMod_BoatBuildingBlock`: layer 134217728, flags `RequireHull` / `RequireNoParentBoat`.
  - `SocketMod_BoatBuildingBlockHeight`: at most ocean level + 5.
  - `SocketMod_BoatBuildingEntityLimit`: per-type count inside `TriggerBoatBuildingArea`.
  - `DeployVolumeRequireBoatBuildingVolume`: every point inside the trigger box.
  - Other guards: `Socket_Specific.cs:40` (child-entity guard), `SocketMod_AreaCheck.cs:51,79`,
    IO entities on boats (Construction.cs:362), deep sea inside a station (Construction.cs:294).
- **Blocks.** `BoatBuildingBlock` is a `BuildingBlock` in an ordinary BuildingManager building.
  - Always demolishable and rotatable (:135, :144). The owner or a player authed on the wheel may
    demolish (:416).
  - Health is `ContributingHealth`: 25, 50 or 75 (:209).
  - Loose blocks decay through `BoatBuildingBlockDecay` (30 min delay).
- **FinishBuilding** (BoatBuildingStation.cs:519):
  1. Collect the blocks in the build area (layer 134217728), plus deployables (mask 2097408,
     1.5 m padding, unparented).
  2. Validate (`ValidBoat`, :1084): 1–180 blocks in one building, ≤ 120 deployables, a wheel, and
     a sail or small engine.
  3. Turn off the netting and clear `On`, then `CreateBoat` (:676): forward comes from the wheel,
     and the box from the blocks' bounds (:1272). This spawns `playerboat.prefab` at ocean level.
- **PlayerBoat.Init** (PlayerBoat.cs:509):
  - Parents every block and deployable with world position kept (:747, :800).
  - Moves block parenting triggers and dismount points onto the boat (:755).
  - Sets size (+6 on Y), health and repair cost (:949, :968), and mass = Σ `ContributingMass`,
    at least 1000 (:1042).
  - Places 9 buoyancy points on the box (:1059), then `SwitchToVehicle`.
- **Edit mode** (`ConvertPlayerBoatToConstruction`, :594):
  - Destroys the body, levels the boat at ocean height, `DistributeHealthAcrossBlocks` (:821),
    unparents everything (:866) and kills the boat.
  - `DeployAndEdit` (PlayerBoat.cs:723) respawns a station from `lastEdit*`.
  - The station also has `ClearArea` (:651) and `CheckAutoClose` (150 s, 2 empty passes, :721).
    On death or kill it finishes the boat and kills the leftover pieces (:746).
- **RPCs:**
  - Station: `ClearArea`, `EditBoat`, `FinishBuilding`.
  - Block: `RPC_WantsPushParentBoat`.
  - SteeringWheel (SteeringWheel.cs:547-680): `RequestEditBoat`, `RequestDeployAndEditBoat`,
    `RequestFinishBuilding`, `RequestFinishBuildingFromWheel`, `RPC_RequestAddLock`,
    `RPC_RequestNewCode`, `RPC_TryMountWithKeycode`.
- **Save:**
  - Station: `ownerId`. Block: `damageTaken`.
  - PlayerBoat writes `size`, `lastEdit*` and `timeSinceLastUsed`. The lock is in the
    SteeringWheel proto (PlayerBoatLock.cs:202).
  - On load, `PostServerLoad` re-runs `Init(loading)` (:611).
- **Damage and privilege:**
  - Hurting a block on a boat damages the boat (BoatBuildingBlock.cs:331). A finished boat decays
    through `WaterVehicleDecay`.
  - `PlayerBoatPrivilege` is a child of the wheel. A player counts as authed when the boat has no
    privilege or no lock (:488). Unfinished blocks take the wheel's privilege
    (DecayEntity.cs:327).

## Ours: have / missing

- **Have:**
  - Planner, sockets, BuildingManager, stability, hammer and decay infrastructure.
  - Boat constructions and sockets in building.json.
  - All boat socket mods and volumes in `out/building/26139947/placement.json`.
  - The protos (`player_boat`, `boat_building_station`, `steering_wheel`).
  - Boat parts without physics, vector-checked in `crates/rsf-vehicle/src/player_boat/`.
  - The tap commands `rsf.bbsat` / `rsf.dumpboat` (`tools/tap/src/ScenarioBoat.cs`).
- **Missing, placement:**
  - The netting socket (`socket.rs:61`) and the boat `BuildingBlock` mod (`socket_mod.rs:150`).
  - The other boat mods fall into `ModKind::Other` and pass unchecked (`building/load_bake.rs:141`).
  - The boat volume is dropped by the loader (`load_bake.rs:220`).
  - The child-entity guard is a TODO (`socket.rs:53`).
  - The planner has no boat branches (`building/placement.rs:131`).
  - Stability has no parented blocks (`stability/check.rs:51`).
- **Missing, truth:**
  - Transforms and scale of the station's BuildArea and trigger.
  - The netting colliders (tag, layer 23).
  - `LimitedEntityType` and `Points` refs, which are still unresolved (`[0,247374]`).
  - Per-block parenting triggers and dismount points (`BoatConstructionSkin`).
- **Missing, entities:** the station, the SteeringWheel with privilege and lock, the PlayerBoat,
  and the edit/finish lifecycle (VEHICLES.md lists them as not ported).
- **Missing, physics:**
  - 9-point buoyancy on a compound body made of the blocks' colliders.
  - Parenting triggers that ride the boat.
  - Sail, engine and rudder forces.
  - The `BakeDragAngles` spherecasts (an input today).

## Work breakdown

1. **Truth and bake gaps (S–M):** station area and netting transforms and colliders, the refs,
   and the skins' triggers and dismount points; loader unit tests.
2. **Placement (M):** the netting socket, the five mods, the volume, the child-entity guard, the
   IO and deep-sea branches, and `CanBuildBBS`. Check with tap vector probes of each `DoCheck` and
   planner probes at `bbsat` positions.
3. **Station and blocks without a boat (M):** spawn and save, edit flags and invokes,
   `ClearArea`, `CheckAutoClose`, kill cleanup, block health, demolish rights and decay. Check with
   a botfarm scenario: place a station, hulls and floors, then demolish and clear.
4. **SteeringWheel, privilege and lock (S–M):** the seven RPCs and the auth rules. Check with
   scenario world checks.
5. **Finish → PlayerBoat (L):** validation, the box and forward math, spawn, `Init`, save/load
   re-init, and edit mode. Check with vector probes against `rsf.dumpboat`, then a save/load
   round trip.
6. **Boat body (L, highest risk):** buoyancy, compound colliders and riding triggers, then forces
   and drag. Check with physics-oracle trajectories from the tap, then a replay.

## Risks

- Physics fidelity dominates the cost. Replays of a sailing boat diverge until step 6 lands.
- Parented `BuildingBlock`s break today's assumption that blocks have no parent. Stability,
  GroundWatch (GroundWatch.cs:119,146), decay, damage forwarding and `AlsoVisCheckParent` are all
  affected.
- Vis queries depend on layers and triggers (134217728, 2097408, 262144, trigger layer 18) that
  our collider metadata may not carry.
- Edit mode moves a whole boat in one step: network update order matters for lockstep.
- A boat can hold 180 blocks and 120 deployables, which may cost performance.

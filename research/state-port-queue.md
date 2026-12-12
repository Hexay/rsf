# State-port queue: missing state ranked by vectored fns unblocked

Built 2026-12-12 from out/emit/scale-emitscale (5939 emitted fns), xref reads/writes, truth 26139947. The registry is the
union of HEAD (fields-vehicles 528b6302e) and origin/fields-{ai,other,electricity,small}.

## Method

- A **blocker** is a runtime-kind field (not saved, constant, convar, asset, ctor or cctor) that an emitted fn reads or
  writes and that has no watch::Field entry. obj types are excluded because their reads come from the vector's pre.
  The result is 1496 fields on 321 Types, blocking 1804 fns. Only 48 of those fns have a vector.
- **State** is the declaring Type, because one Type's fields usually map to one ours Component or Resource.
- **sole** counts fns whose only blockers are on this Type, so porting this state alone unblocks them. **fns** counts
  every fn that touches the Type.
- **vec** means a vector exists, either `data/vectors/<Fn>.jsonl` or `out/autoprobe/vec-er/<Fn>.jsonl` (686 total).
- Rows are ranked by sole∩vec, then fns∩vec, then sole.
- **src** says where each field's status comes from:
  - `listed`: in out/fields-{ai,vehicles}/UNPORTED.md, meaning ours has no storage. Port the state.
  - `blocked`: in out/fields-ai/BLOCKED.md. The state exists, but in an `Excl` brain part, so it needs a `&World`
    accessor.
  - `todo`: not covered by any agent's list. It may need only an entry, or it may need a port. Check the type's
    sheet in out/emit/fields/<group>/<Type>.md.
- fields-small and fields-electricity left no UNPORTED list, so their remaining rows show as `todo`.
- **owner** is the module holding most `/// port: Type.*` fns.

## Top 30

| # | state (Type) | sole∩vec | fns∩vec | sole | fns | src | owner | fields |
|---|---|---|---|---|---|---|---|---|
| 1 | GrowableEntity | 5 | 6 | 8 | 9 | todo:7 | rsf-server/farming | artificialLightExposure, artificialTemperatureExposure, planter, seasons +3 |
| 2 | NPCVendingMachine | 5 | 5 | 8 | 9 | todo:8 | rsf-server/deployable, rsf-deploy/vending | BypassDynamicPricing, RefillTime, cachedBiWeekly, cachedWeekly +4 |
| 3 | ElectricBattery | 3 | 3 | 5 | 5 | todo:6 | rsf-server/io | AddChargeCB, TickUsageCB, auxConnectedList, connectedList +2 |
| 4 | ModularCar.DriverSeatInputs | 3 | 3 | 4 | 4 | todo:4 | rsf-server/vehicle (no port) | handbrakeInput, steerInput, steerMod, throttleInput |
| 5 | AIBrainSenses | 2 | 2 | 14 | 16 | blocked:26 | rsf-npc/senses | Memory, ignoreSafeZonePlayers, LastThreatTimestamp, MemoryDuration +22 |
| 6 | Door | 2 | 2 | 8 | 11 | todo:15 | rsf-deploy/doors | NavMeshLink, NavMeshVolumeAnimals, NavMeshVolumeHumanoids, NpcTriggerBox +11 |
| 7 | IOEntity | 2 | 2 | 3 | 3 | todo:3 | rsf-server/io | changedCount, lastChangeTime, lastResetIndex |
| 8 | MiningQuarry | 2 | 2 | 2 | 2 | todo:1 | rsf-deploy/quarry | _linkedDeposit |
| 9 | BaseEntity | 1 | 5 | 25 | 64 | todo:11 | rsf-server/entity | IsForceUpdatingTriggers, _autosaveBuffer, _components, _sendPackedSyncVarQueueAction +7 |
| 10 | AutoTurret | 1 | 2 | 6 | 8 | todo:11 | rsf-server/autoturret | GlobalPowerCounter, booting, cachedTransf, gunAimInitialPitchOrTotalRot +7 |
| 11 | BaseMountable | 1 | 1 | 32 | 71 | todo:6 | rsf-server/vehicle | customPlayerCollider, dismountPositions, eyeCenterOverride, eyePositionOverride +2 |
| 12 | BaseNavigator | 1 | 1 | 31 | 31 | blocked:15, todo:12 | rsf-server/npc | AStarGraph, Agent, BaseEntity, CurrentNavigationType +23 |
| 13 | BaseAIBrain | 1 | 1 | 30 | 31 | blocked:20, todo:4 | rsf-server/npc | AIDesign, CurrentState, DesigningPlayer, Events +20 |
| 14 | ItemDefinition | 1 | 1 | 27 | 33 | todo:8 | rsf-server/item, truth | _blueprint, _skins2, _worldModelMass, category +4 |
| 15 | BaseNetworkable | 1 | 1 | 16 | 25 | todo:8 | rsf-server/entity | IsDestroyed, _NetworkCache, _SaveCache, _limitedNetworking +4 |
| 16 | Buoyancy | 1 | 1 | 16 | 21 | listed:1, todo:21 | rsf-server/item_physics, rsf-vehicle/marine | BuoyancyPriority, timeOutOfWater, SubmergedChanged, _sleepCallback +18 |
| 17 | NPCPlayer | 1 | 1 | 12 | 17 | todo:13 | rsf-server/npc | NavAgent, VirtualInfoZone, _isDormant, lastGunShotTime +9 |
| 18 | AIInformationZone | 1 | 1 | 6 | 6 | todo:11 | rsf-server/npc | UseCalculatedCoverDistances, bounds, coverPointArray, grid +7 |
| 19 | BaseOven | 1 | 1 | 3 | 4 | todo:3 | rsf-deploy/ovens | _inputSlotIndex, _materialOutputCache, _outputSlotIndex |
| 20 | EntityFlag_Toggle | 1 | 1 | 2 | 2 | todo:2 | rsf-server/deployable | hasRunOnce, lastToggleOn |
| 21 | PlanterBox | 1 | 1 | 2 | 2 | todo:5 | rsf-server/farming | artificialLightExposure, lastRainCheck, plantArtificalTemperature, plantTemperature +1 |
| 22 | OrnateFrame | 1 | 1 | 1 | 1 | todo:1 | rsf-deploy/signs | __sync_FrameText |
| 23 | RHIB | 1 | 1 | 1 | 1 | todo:1 | rsf-vehicle/boat | targetGasPedal |
| 24 | Network.Net | 0 | 4 | 23 | 58 | todo:1 | (global: Net.sv) | sv |
| 25 | Rust.Application | 0 | 2 | 45 | 82 | todo:3 | (global flags) | isLoading, isLoadingSave, isServerStarted |
| 26 | TrainCar | 0 | 1 | 15 | 17 | listed:11, todo:1 | rsf-server/vehicle, rsf-vehicle/train_set | _frontTrackSection, completeTrain, coupledBackwards, decayingFor +8 |
| 27 | GroundVehicle | 0 | 1 | 7 | 14 | listed:1, todo:5 | rsf-server/vehicle | Velocity, dragMod, dragModDuration, engineController +2 |
| 28 | ModularCar | 0 | 1 | 7 | 12 | listed:3, todo:9 | rsf-server/vehicle | CarLock, cachedFuelFraction, carPhysics, collisionCheckBounds +8 |
| 29 | TrainEngine | 0 | 1 | 4 | 5 | listed:2, todo:1 | rsf-server/vehicle, rsf-vehicle/train_port | engineController, engineDamage, engineLocalOffset |
| 30 | ContainerIOEntity | 0 | 1 | 2 | 3 | todo:3 | rsf-server/loot | LastLootedBy, cachedAdaptor, isLootable |

Only 31 Types have any vectored fn behind them, so rows 1–30 cover nearly all of the vector payoff. Rows 24 and 25 are
globals, not per-entity state: one Resource each would unblock 23 (Net.sv) and 45 (Application flags) fns outright.

## Named candidates

These have no vectored fn behind them. Each is ranked by sole: rank / sole / fns.

| Type | rank | sole | fns |
|---|---|---|---|
| Climate | 40 | 17 | 17 |
| SpawnGroup | 52 | 10 | 12 |
| BuildingBlock | 55 | 8 | 14 |
| TerrainMeta | 60 | 8 | 8 |
| Construction | 63 | 7 | 19 |
| PuzzleReset | 67 | 7 | 9 |
| ServerOcclusion | 69 | 7 | 7 |
| SpawnHandler | 116 | 4 | 4 |
| MagnetCrane | 133 | 3 | 5 |
| Workbench | 196 | 2 | 5 |

Their payoff is vector capture first, then the port.

## Caveats

- Vector coverage, not state, is the binding constraint: 48 of the 1804 blocked fns have vectors. Capturing vectors for
  the high-sole rows (BasePlayer: 61 fields, 84 sole; LegsAnimator; LivestockAnimal; RustNavMeshAgent; BoatAI) moves
  more than porting their state.
- sole ignores ctor and asset fields (also unregistered), so some "unblocked" fns may still read a null asset field.

# Events: coverage (vanilla 26139947)

Part of docs/server/EVENTS.md. Check names are tests in `crates/rsf-server/tests/server/tests/`
(EVENTS.md § Checks) unless noted.

| System | Ours | Check |
|---|---|---|
| `event_airdrop` (CargoPlane, SupplyDrop, SupplySignal) | ported; plane Save/Load (disk) | airdrop world check |
| `event_helicopter` (PatrolHelicopter) | ported | HELI.md § Checks |
| `event_cargoship` + scientists | ported (Load: `save.rs`); `HarborProximityManager`, the radiation volume not | `cargoship_matches_vanilla` |
| `event_cargoheli` (CH47) | ported | `ch47_matches_vanilla` |
| `event_roadbradley` | ported; `WipeTimer` gate never passes (as vanilla here) | BRADLEY.md |
| `event_f15e` | ported; `WipeTimer` gate never passes (as vanilla here) | `f15_matches_vanilla` |
| `event_halloween` (HalloweenHunt) | ported | regress `events27-halloween` |
| `event_travellingvendor` | gate only (no ring road on our worlds) | — |
| `EventScheduleWipeOffset` / `WipeTimer` | no instance on our worlds; cron wipe time missing | RCON `wipetimer.printwipe` |
| Easter `EggHuntEvent` (no schedule; spawned by hand) | ported with the hunt | unchecked |
| Oil rig hackable crate | ported | replays |
| Oil rig CH47 reinforcements (`CH47ReinforcementListener`) | ported (`ch47/reinforce.rs`) | `ch47_reinforce_matches_vanilla` |
| Oil rig RHIBs (`ScientistBoatOilrigManager`, BoatAI) | ported | VEHICLES.md |
| Monument puzzles: `PuzzleReset` | ported (EVENTS.md § Puzzles) with the pre-reset radiation zone (no reset toast: no active reset sets `broadcastResetMessage`) | regress `events28-keycard` |
| Keycard doors (`CardReader`, `FuseBox`) / `PressButton` | ported | repro `keycard.txt` |
| `NoPlayersIOReset` | ported (`io/no_players_reset.rs`): only on `traincaboose.entity`/`.static` (its two light switches, 50 m, 180 s; truth spawngroups.json `noPlayersResets`) | tests `caboose_wires.rs` |
| Launch site Bradley (`BradleySpawner`) | ported (BRADLEY.md § Launch site); world 3500/12345 in `out/w3500-12345/` | BRADLEY.md |
| Excavator (`ExcavatorArm`, `DieselEngine`; `ExcavatorSignalComputer`) | ported (EVENTS.md § Excavator) | `excavator_matches_vanilla` |
| MLRS | ported | VEHICLES.md § MLRS |
| Deep sea (`DeepSeaManager`) | open/close cycle, island nav meshes, `ExcavatorSignalComputer` ported (EVENTS.md § Deep sea); notification, planter boxes missing | `deepsea_cycle_matches_vanilla` |
| Dive sites | populations ported | heli main check |
| XMas refill, `SantaSleigh`, `AdventCalendar` (`xmas.enabled` off) | missing | — |
| `ConvarTimedPrefabSpawner` (interval 0: off) | missing | — |

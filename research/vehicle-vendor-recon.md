# Vehicle-vendor path: recon (2026-11-20, vehicles47)

Vanilla paths are relative to `out/decomp/26139947/src/Assembly-CSharp/`; ours to the repo root.

## Vanilla chain
- RPCs, all MaxDistance 3: `Server_BeginTalking` 2112414875 (1/s), `Server_EndTalking` 1597539152 (1/s),
  `Server_ResponsePressed` 2713250658 (5/s). `Server_RewardChoiceSelected` 458746537 is missions only.
- `Server_BeginTalking(BasePlayer)` (NPCTalking.cs:324): CanTalkTo (on the ground or flying) →
  CleanupConversingPlayers → GetConversationFor (VehicleVendor: conversations[0]) → conversingPlayers
  add + `SetActiveTalkingToNpc` (BasePlayer.cs:4708) → `UpdateFlags` (VehicleVendor: Reserved1 =
  IsPadOccupied) → GetFirstSpeechNodeFrom(entryPoint.resultingNode) + PassesConditions per response →
  ClientRPC `Client_StartConversation(int conv, int node, bool missionDone, ConversationResponseStatesList)`.
  The mission branches (:331–359, :384) are skipped for vendors.
- `Server_EndTalking` → `Server_OnConversationEnded` (:277).
- `Server_ResponsePressed` (:426): body Int32 node, Int32 response, UInt32, UInt32, EntityID. Steps:
  range check; if the response has conditions, UpdateFlags first; on pass → OnConversationAction(actionString)
  and the next node is resultingSpeechNode, else GetFailedSpeechNode. Node −1 → `Client_EndConversation`;
  otherwise `Client_ForceSpeechNode(int, ConversationResponseStatesList)`. Mission branches :442–490.
- `OnConversationAction` (:559):
  - other conversing players get the ActionEventOtherPlayerInvoked node;
  - scrap: FindItemsByItemID, sum the stacks; too poor → the ActionEventPlayerTooPoor node, then stop;
    else `UseItem` each stack in order (not Take);
  - lastActionPlayer set → `BroadcastEntityMessage(msg, range)` (BaseEntity.cs:4835, Vis mask 1218652417)
    → cleared.
  - A too-poor player gets two ForceSpeechNodes.
- `VehicleSpawner.OnEntityMessage` → `SpawnVehicle` (VehicleSpawner.cs:182):
  - CleanupArea: layer 32768 IVehicleSpawnUser (a Boats spawner keeps helis), plus ServerGib;
  - NudgePlayersInRadius: MovePosition + `ForcePositionTo`; additionalNudgeTrigger; not NPC, not
    mounted, connected;
  - spawn at spawnOffset → SetupOwner(owner, pos, safeRadius) → AddStartingFuel → AddStartingFlares.
- Starting fuel: BaseVehicle floor(capacity × 0.2); rowboat 50; PlayerHelicopter 100; submarine 50;
  balloon 75.
- Linking: VehicleVendor.ServerInit FindVehicleSpawner (nearest within 40 m that SpawnsFor one of its
  messages); VehicleSpawner.ServerInit FindRepairableVehiclePad, and LinkVehicleVendors unless loading.
  IsPadOccupied = an occupant that is not IsDespawnEligable (spawnTime + 300 s).
  Conversation_IsPadUsable: vehicle.padrepairsrequired (default true), no pad, or pad.IsRepaired.
- Conditions: ConversationCondition.Passes (ConversationData.cs:286) switches on ConditionType (:243),
  then applies `inverse`. Vendors use HasScrap(2), ProviderBusy(3, Reserved1), ConVar(7,
  NPC_ConVars.vendor_*_enabled), VehiclePadRepaired(26), HasHealth(1). Branch nodes are resolved
  in GetFirstSpeechNodeFrom (:502).

## Data
- Dump ConversationData: shortname; entryPoint; speechNodes[$type, Guid, shortname,
  responses{conditions[type, amount, string, mission, inverse, failedSpeechNode], actionType,
  actionString, resultingSpeechNode}]; controlNodes[$type, Branch condition / true / false,
  ActionEvent resultingNode].
  Gotchas: SerializeReference arrays (tag `$type` yourself); Guid is `<Guid>k__BackingField`.
- entities.json already has the vendors:
  - bandit_conversationalist (Airwolf): conversations AirWolfHeliVendor and
    VehicleVendorOccupiedConversation; actions mini 750, transport 1250, attack 2250, hab 150; range 40.
  - boat_shopkeeper: BoatVendor; boat 125, rhib 300, sub 200, subduo 300; range 20.
  - Spawners: AirWolfSpawner (safe 10), BoatSpawner (safe 35, NudgeTrigger), HorseSpawner.
- Ours: nothing ported. Our map (12345/1000) has 2 boat_shopkeepers and 2 boatspawners, and no airwolf.

## Reuse in ours
- `vehicle/owner.rs` setup_owner.
- `vehicle/engine/scenario.rs:149` fuel (extract it).
- `building/pay.rs` get_amount / use_items.
- `entity/antihack.rs` FORCE_POSITION_TO.
- `rpc_router.rs:84–100`; RpcRead pattern at `vehicle/horse_loot.rs`.
- `entity/rpc.rs:23` client_rpc.
- Truth: `tools/truth/src/HorseDump.cs` pattern; register in `TruthMod.cs:100–150`.
- Tap: ResponsePressed body via the NetRead-from-bytes trick in `ScenarioHorse.cs:48–62`.

## Split
1. Generic NPCTalking + data: ConversationDump.cs, truth/conversations.rs, npc/talking/{mod, graph,
   conditions, action}.rs, ScenarioTalk.cs.
2. Vehicle vendor: entity/broadcast.rs, vehicle/vendor.rs, vehicle/spawner/{mod, area, starting}.rs.
Later: HorseSpawner, RepairableVehiclePad, NPCShopKeeper Greeting, the mission branches.

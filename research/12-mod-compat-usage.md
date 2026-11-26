# 12 — Mod compatibility: ranked usage, proxy risk counts, Harmony (2026-11-12, build 26139947)

Split from research/12-mod-compat.md (method, coverage curve, risks there). Full tables:
`out/modscan/tables.md` (`task modscan`).

## Ranked usage (top 50 plugins)

**Game types** (plugins using the type by name or through a member it declares):

| # | type | plugins | # | type | plugins |
|---|---|---|---|---|---|
| 1 | `BasePlayer` | 49 (98%) | 16 | `HitInfo` | 20 |
| 2 | `BaseNetworkable` | 43 (86%) | 17 | `NetworkableId` | 20 |
| 3 | `BaseEntity` | 42 (84%) | 18 | `FacepunchBehaviour` | 19 |
| 4 | `ItemDefinition` | 37 (74%) | 19 | `SingletonComponent` | 19 |
| 5 | `Item` | 33 (66%) | 20 | `UnityEngine.ArgEx` (Facepunch) | 18 |
| 6 | `ItemManager` | 32 (64%) | 21 | `ServerMgr` | 18 |
| 7 | `Network.Networkable` | 30 (60%) | 22 | `Network.Connection` | 18 |
| 8 | `Facepunch.Pool` | 29 (58%) | 23 | `StorageContainer` | 17 |
| 9 | `ItemContainer` | 27 (54%) | 24 | `GameManager` | 16 |
| 10 | `BaseCombatEntity` | 27 (54%) | 25 | `RelationshipManager` | 15 |
| 11 | `PlayerInventory` | 25 (50%) | 26 | `Rust.DamageTypeList` | 15 |
| 12 | `ConsoleSystem` | 23 | 27 | `TerrainMeta` | 14 |
| 13 | `ConsoleSystem.Arg` | 22 | 28 | `BaseEntity.Flags` | 14 |
| 14 | `Translate.Phrase` | 21 | 29 | `EncryptedValue` | 14 |
| 15 | `PlayerEyes` | 21 | 30 | `ListHashSet` | 14 |

**Game members:**

| # | member | plugins | # | member | plugins |
|---|---|---|---|---|---|
| 1 | `BasePlayer::UserIDString` | 41 | 16 | `BasePlayer::eyes` | 21 |
| 2 | `BasePlayer::userID` | 37 | 17 | `BaseNetworkable::ShortPrefabName` | 20 |
| 3 | `Item::info` | 30 | 18 | `BaseEntity::OwnerID` | 19 |
| 4 | `ItemDefinition::shortname` | 30 | 19 | `Network.Networkable::ID` | 19 |
| 5 | `BaseNetworkable::net` | 30 | 20 | `SingletonComponent::Instance` | 19 |
| 6 | `Facepunch.Pool::Get` | 28 | 21 | `BaseNetworkable::IsDestroyed` | 18 |
| 7 | `BasePlayer::activePlayerList` | 27 | 22 | `ArgEx::Player` | 18 |
| 8 | `ItemDefinition::itemid` | 26 | 23 | `Translate.Phrase::english` | 18 |
| 9 | `BasePlayer::displayName` | 25 | 24 | `Item::Remove` | 18 |
| 10 | `Item::amount` | 25 | 25 | `Network.Networkable::connection` | 18 |
| 11 | `BasePlayer::inventory` | 24 | 26 | `ItemDefinition::displayName` | 17 |
| 12 | `ItemContainer::itemList` | 24 | 27 | `Item::skin` | 17 |
| 13 | `BasePlayer::IsConnected` | 24 | 28 | `BaseNetworkable::SendNetworkUpdateImmediate` | 17 |
| 14 | `Facepunch.Pool::FreeUnmanaged` | 23 | 29 | `NetworkableId::Value` | 16 |
| 15 | `ItemManager::FindItemDefinition` | 21 | 30 | `GameManager::server` | 16 |

Distinct game items by kind: 690 types, 951 fields, 933 methods, 264 properties, 214 enum values, 52 consts,
36 constructors, 6 events.

**Unity:**

- Types:
  - `Component` (39)
  - `Vector3` (36)
  - `Transform` (32)
  - `Object` (31)
  - `GameObject` (30)
  - `Mathf` (29)
  - `MonoBehaviour` (25)
  - `Physics` (21)
  - `RaycastHit` (21)
  - `Random` (20)
  - `Time` (19)
  - `Quaternion` (18)
  - `TextAnchor` (16)
  - `Collider` (14)
  - `Color` (11)
- Members:
  - `Component.transform` (32)
  - `Transform.position` (32)
  - `GetComponent` (27)
  - `Random.Range` (20)
  - `Object.Destroy` (20)
  - `Physics.Raycast` (20)
  - `GameObject.AddComponent` (17)
  - `StartCoroutine` (16)
  - `Time.realtimeSinceStartup` (15)
- Source patterns (grep over the plugin sources):
  - 17 plugins declare their own MonoBehaviour/FacepunchBehaviour classes.
  - 7 implement `Update`/`FixedUpdate`.
  - 4 implement `OnTrigger*`.
  - 22 use `Invoke`/`InvokeRepeating`.
  - 22 do physics queries or `Vis.Entities`.
  - None start threads.

**Oxide:**

- Members:
  - `Info` attribute (50)
  - `Plugin.Config` / `LoadDefaultConfig` (47)
  - `DynamicConfigFile.WriteObject`/`ReadObject` (45/44)
  - `SaveConfig` (42)
  - `permission.RegisterPermission` (40)
  - `lang.GetMessage`/`RegisterMessages` (38)
  - `UserHasPermission` (36)
  - `Interface.Oxide` (35)
  - `DataFileSystem` (31)
  - `timer` (30)
  - `Unsubscribe` (29) / `Subscribe` (18)
  - `Interface.CallHook` (27)
  - `Plugin.Call` (24)
  - `[PluginReference]` (25)
  - Covalence `IPlayer` (25)
  - `[ConsoleCommand]` (19) / `[ChatCommand]` (17)
  - CUI (`CuiHelper.AddUi`/`DestroyUi`, 17)
- Library: Newtonsoft.Json in 41 plugins (`[JsonProperty]` for config), `JObject` in 13.
- Takeaway: plugins use Oxide's config, permission, lang, timer, data and CUI APIs, and talk to each other.
  Almost all of that lives in Oxide.Core.

**Hooks implemented** (345 distinct of 782 in the catalog; plugins in parentheses; opj injection site; ✓ = we
already have a `/// port:` of that site):

| # | hook | plugins | site |
|---|---|---|---|
| 1 | `LoadDefaultConfig` | 47 | framework |
| 2 | `Unload` | 42 | framework |
| 3 | `OnServerInitialized` | 40 | `ServerMgr.OpenConnection` |
| 4 | `Init` | 36 | framework |
| 5 | `LoadDefaultMessages` | 35 | framework |
| 6 | `OnPlayerDisconnected` | 21 | `ServerMgr.OnDisconnected` ✓ |
| 7 | `OnPlayerConnected` | 19 | `BasePlayer.PlayerInit` ✓ |
| 8 | `OnServerSave` | 18 | `SaveRestore.DoAutomatedSave` |
| 9 | `OnNewSave` | 17 | `SaveRestore.Load` ✓ |
| 10 | `OnEntityKill` | 15 | `BaseNetworkable.Kill` ✓ |
| 11 | `OnEntitySpawned` | 15 | `BaseNetworkable.Spawn` |
| 12 | `OnEntityTakeDamage` | 14 | `BaseCombatEntity.Hurt`/`OnAttacked` (3 sites) ✓ |
| 13 | `Loaded` | 11 | framework |
| 14 | `OnPlayerSleepEnded` | 11 | `BasePlayer.EndSleeping` ✓ |
| 15 | `OnEntityDeath` | 9 | `BaseCombatEntity.Die` (3 sites) ✓ |
| 16 | `OnPluginLoaded`/`Unloaded` | 8 | framework |
| 17 | `OnServerShutdown` | 8 | `ServerMgr.Shutdown` |
| 18 | `CanLootEntity` | 7 | 8 sites (corpse, containers, horse…) |
| 19 | `OnPlayerRespawned` | 6 | `BasePlayer.RespawnAt` ✓ |
| 20 | `CanLootPlayer` | 5 | `BasePlayer.CanBeLooted` ✓ |
| 21 | `OnCollectiblePickup` | 5 | `CollectibleEntity.DoPickup` ✓ |
| 22 | `OnDispenserGather` | 5 | `ResourceDispenser.GiveResourceFromItem` ✓ |
| 23 | `OnEntityBuilt` | 5 | `Planner.DoBuild` ✓ |
| 24 | `OnLootEntity` | 5 | `PlayerLoot.StartLootingEntity` |
| 25 | `OnPlayerSleep` | 5 | `BasePlayer.StartSleeping` ✓ |

Per-tick hooks barely appear: `OnPlayerTick` (1), `OnPlayerInput` (2), `OnTick` (1), `CanNetworkTo` (0).
The hot path that matters is `OnEntityTakeDamage` (14).

## Risk counts for the proxy design

- **Field writes.**
  - 38/50 plugins write game fields: 1,256 sites over 439 distinct fields. The top ones are `Item.amount`
    (19 plugins), `Item.name` (9), `BaseEntity.skinID` (8), `BaseProjectile.Magazine.contents` (8),
    `Item.skin` (7), `MetabolismAttribute.value` (6), `ItemContainer.capacity` (6) and
    `HitInfo.damageTypes` (6).
  - Plugins also write definition data that vanilla treats as live and mutable: `ItemBlueprint.time`,
    `amountToCreate`, `workbenchLevelRequired` and `ItemDefinition.stackable`. Our item and blueprint data must
    be read at use time, not folded in at bake time.
  - Property sets add 85 more: `Item.condition` (11), `Transform.position` (9), `BaseEntity.OwnerID` (6),
    `Behaviour.enabled` (6).
- **ref/out on fields:** 5 members across 4 plugins (`BasePlayer.serverClan`, `Signage.textureIDs`, …). These
  are the only source-level breakages if fields become properties.
  - Not measured: mutating a struct-typed game field in place (`ent.someVector.x = …`) also breaks once the
    field is a property (CS1612). A scanner pass should count it before the stand-in design is fixed.
- **Members inaccessible in vanilla:** 182 distinct members across 34 plugins. Examples:
  `EntityComponent.baseEntity` (7), `Item._maxCondition`, `BaseNetworkable.isSpawned`,
  `BaseCombatEntity._health`/`_maxHealth` and `CodeLock.hasCode`. Make everything public, as Oxide does.
- **Reflection.**
  - 9 plugins use reflection, mostly on their own config types.
  - Only BetterLoot reaches into the game (`LootSpawn.Entry.extraSpawns`, Cow/Sheep timers via `AccessTools`).
  - One plugin passes `BindingFlags.NonPublic`.
  - In HarmonyMods, grep counts 54 `AccessTools.Method`, 28 `FieldRef`/`FieldRefAccess`, 13
    `AccessTools.Field` and 51 `BindingFlags.NonPublic`. A stand-in for Harmony has to mirror private members
    by their real names.
- **Harmony inside top-50 plugins:** 3 plugins (BetterLoot 33 patches, Vanish 6, HumanNPC 1).

## Harmony

| group | mods | with patches | prefix/postfix only | patches | kinds | skipping prefix | `__result` | ref args | `___field` | dynamic target |
|---|---|---|---|---|---|---|---|---|---|---|
| vanilla HarmonyMods | 29 | 25 | 20 (80%) | 210 | Prefix 121, Postfix 60, Transpiler 28, Finalizer 1 | 81 | 47 | 41 | 3 | 81 |
| Oxide-hosted Harmony | 37 | 32 | 21 (66%) | 49 | Prefix 29, Transpiler 14, Postfix 6 | 27 | 8 | 1 | 0 | 0 |
| top-50 plugins | 50 | 3 | 2 | 40 | Prefix 18, Postfix 16, Finalizer 6 | 10 | 12 | 3 | 0 | 4 |
| **all patching mods** | 60 | 60 | **43 (72%)** | 299 | Prefix 168, Postfix 82, Transpiler 42, Finalizer 7 | 118 | 67 | 45 | 3 | 85 |

- **Share by patch:** 250/299 (84%) are prefix/postfix.
- **Transpiler mods:** 16 of the 60 patching mods: 5 vanilla (Auxide, CustomGenerator, Facepunch.GatherManager,
  …) and 11 Oxide-hosted.
- **Behaviour Rust-side sites must support:**
  - 118 prefixes return `bool`, so they can skip the original.
  - 67 patches read or write `__result`.
  - 45 take original arguments by `ref`.
- **Dynamic targets:** 85 patches choose their target at runtime (`TargetMethod`, table-driven). That works
  only if reflection over the stand-in finds the same type/method names as vanilla.
- **Targets:** 163 distinct, a flat tail.
  - Most patched:
    - `Bootstrap.StartupShared` (6 mods)
    - `BasePlayer.PlayerInit` (5)
    - `ServerMgr.OpenConnection` (4)
    - `ResourceDispenser.GiveResourceFromItem` (3)
    - `ConVar.Chat.Broadcast` (3)
    - `SaveRestore.DoAutomatedSave` (3)
  - Then `BaseCombatEntity.Die`, `BasePlayer.OnDisconnected`, `BasePlayer.ShouldDropActiveItem`,
    `CollectibleEntity.DoPickup`, `ConVar.Chat.say`/`sayImpl`, `ItemCrafter.GetScaledDuration`,
    `ResourceDispenser.AssignFinishBonus` and `SaveRestore.Load` (2 each).
  - 4 targets no longer exist on 26139947 (e.g. Auxide's `*.CanPickup`, BetterLoot's
    `BaseMission.GiveRewards`). These mods are already broken on vanilla.
- **Game types used by Harmony mods:**
  - `BasePlayer` (36 mods)
  - `BaseNetworkable` (24)
  - `IHarmonyModHooks` / `OnHarmonyModLoadedArgs` (23, the loader interface)
  - `BaseEntity` (21)
  - `ConsoleSystem` (17)
  - `ServerMgr` (15)
  - `HitInfo` (11)
  - `Network.Connection` (11)
  - `Item` (10)

  It is the same core as the plugins, plus the HarmonyMods loader interface.
- **Harmony 1:** all 37 Oxide-hosted mods use the Harmony 1 API (`HarmonyInstance`), which the server no
  longer ships (it moved to Harmony 2 in 2024). Treat them as legacy: support Harmony 2 only.

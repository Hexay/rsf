# 12 — Oxide plugin and HarmonyMod compatibility: how big is it?

Measured 2026-11-12 against build 26139947 with `tools/modscan` (Roslyn, C#). Inputs and raw output live in
`out/modscan/` (never committed): `tools/modscan/fetch.sh` fetches them, `task modscan` regenerates
`out/modscan/usage.json` (per-mod data + summary) and `out/modscan/tables.md` (every ranked table, longer than
the excerpts here).

## Bottom line

- **The top 50 umod plugins touch 3,146 distinct game items** (784 types, 2,456 members; 2,190 once enum values
  and constants are dropped), **358 Unity items** and **390 Oxide items**. That is ~13% of Assembly-CSharp's
  ~5,800 types and ~2.4% of its ~38,800 methods. The surface is large but bounded and measurable.
- **Coverage curve (game members with behaviour): 421 → 50% of plugins, 916 → 80%, 1,675 → 95%, 2,190 → 100%.**
  Half the plugins are small; the last 10% (RaidableBases, CopyPaste, DangerousTreasures, TruePVE, BetterLoot)
  each drag in hundreds of members.
- **Oxide itself is MIT-licensed and Oxide.Core targets netstandard2.0.** The "reimplement Oxide" layer is mostly
  *host Oxide.Core on CoreCLR*. The real work is the game proxies and the Unity shim.
- **Fields dominate the game API:** 11,776 field references vs 6,683 method calls. 38/50 plugins write game
  fields (1,256 sites, 439 distinct fields). Because plugins are compiled from source, the stand-in can expose
  those fields as properties. Only 5 ref/out field uses (4 plugins) break that.
- **35/50 plugins don't compile against vanilla Assembly-CSharp** (CS0122). They use members that Oxide's
  patcher makes public (1,519 modifiers in `Rust.opj`). The stand-in has to be all-public.
- **Reflection on game internals is rare in plugins:** 9/50 use reflection at all, 1 on game types
  (BetterLoot), 1 uses `BindingFlags.NonPublic`. HarmonyMods are the opposite: `AccessTools.*`, `FieldRef` and
  `NonPublic` are routine.
- **Harmony: 72% of the 60 patching mods use only prefix/postfix (80% of vanilla HarmonyMods), and 84% of all
  299 patches are prefix/postfix.** Transpilers appear in 16 mods (27%), concentrated in older Harmony-1
  Oxide-hosted plugins (11/32). Patch targets are a flat long tail: 163 distinct methods, and the most-patched
  one (`Bootstrap.StartupShared`) appears in only 6 mods.
- **Effort to "80% of the top 50 drop-in": roughly 27–40 engineer-weeks, or 31–47 with Harmony routing.** The
  gate is gameplay ports more than interop (§ Effort).

## Method

- **Plugins.** The top 50 Rust plugins on umod.org by downloads (search API, `sort=downloads`, `.cs` downloads
  only), 186,814 non-blank lines in total, median 1,258 lines per plugin. List and download counts:
  `out/modscan/top50.tsv`. GatherManager has 746k downloads and PathFinding 106k.
- **Harmony sample, 66 mods in two groups.**
  - *vanilla* (29): real `HarmonyMods/` DLL projects. Sources: Facepunch's own GatherManager example,
    RustServerMetrics, NoSteam, ZeroPopFPSLimit, HarmonyCustomGenerator, Harmony.Loot, OpenNexus, Ipv4Only,
    Auxide, plus 20 small single-purpose mods from Grimm530/HarmonyMods (only those with ≤3 source files, so
    one author doesn't dominate).
  - *oxidehosted* (37): Eoin-McCartan/Rust.HarmonyMods, Oxide plugins that apply Harmony 1 patches.
  - Codefling's free mods need a login to download, so they weren't sampled. "Popular" can't be measured for
    Harmony mods (no download counts), so treat this group as a sample, not a top-N.
- **Resolution.** Each plugin file, and each Harmony mod directory, is compiled on its own with Roslyn against
  the server's real `RustDedicated_Data/Managed/*.dll` plus Oxide 2.0.7900's DLLs.
  - Oxide.References' bundled Newtonsoft replaces the server's copy.
  - Imports use `MetadataImportOptions.All`, so private members still bind as candidates. Inaccessible members
    are counted, not lost.
- **What gets recorded.** Every bound type/member outside the mod's own source, layered by assembly:
  - *game* = Assembly-CSharp, Facepunch.\*, Rust.\*
  - *unity* = UnityEngine.\*, Unity.\*
  - *oxide* = Oxide.\*
  - *bcl* = System/mscorlib
  - *lib* = Newtonsoft and other libraries

  Overloads collapse to one item per method name. A member is counted under its *declaring* type, so
  `player.transform` is `UnityEngine.Component::transform`.
- **Writes:** assignment, compound assignment, ++/-- and ref/out on fields and properties.
- **Reflection:** calls into `System.Type`, `System.Reflection.*`, `Activator`, `Delegate`, and Harmony's
  `AccessTools`/`Traverse`, with the `typeof(X)` and string-literal target when one is present.
- **Hooks.**
  - The catalog is every `HookName` in Oxide.Rust's `Rust.opj` (740 names at 853 sites), plus hooks Oxide's
    own DLLs raise (Cecil scan for `ldstr` before `Call*Hook*`).
  - Three framework hooks raised through indirection (Init, Loaded, OnFrame) are listed explicitly.
  - A plugin implements a hook when its Plugin subclass declares a method with that name, or has `[HookMethod]`.
- **Harmony patches.**
  - `[HarmonyPatch]` classes are matched on syntax, so Harmony 1 sources resolve too.
  - Manual `harmony.Patch(original, prefix:, …)` calls are resolved through `AccessTools.Method` /
    `typeof(T).GetMethod`.
  - Table-driven `Patch(definition.TargetMethod, …)` calls count the mod's unattributed `Prefix`/`Postfix`
    methods as `<data-driven>` patches.
  - `TargetMethod()` classes count as `<TargetMethod>`.
- **Coverage curve.** Greedy set union: repeatedly admit the plugin that needs the fewest items not yet
  implemented. A plugin is covered only when *every* item it uses in that layer is implemented. Greedy gives an
  upper bound on the true minimum, which is good enough here.
- **Caveats.**
  - 38/50 plugins have compile errors against vanilla. In order of frequency: CS0122 (Oxide-publicized
    members, 35 plugins), CS1061 (members Oxide adds, e.g. `BasePlayer.IPlayer`, or that drifted between
    builds, 17 plugins), and a few overload mismatches.
  - Bindings that fail outright (CS1061) are missing from the counts. The counts are therefore a slight
    undercount.

## Coverage curve

Items needed to fully cover N of the 50 plugins (the number in parentheses is N):

| set | total | 50% (25) | 80% (40) | 95% (48) | 100% (50) |
|---|---|---|---|---|---|
| game items (types + members) | 3,146 | 605 | 1,377 | 2,464 | 3,146 |
| game members | 2,456 | 470 | 1,032 | 1,903 | 2,456 |
| game members with behaviour (no enum values/consts) | 2,190 | 421 | 916 | 1,675 | 2,190 |
| game types | 784 | 157 | 364 | 647 | 784 |
| Unity items | 358 | 65 | 174 | 283 | 358 |
| Oxide items | 390 | 129 | 236 | 312 | 390 |
| hooks implemented | 345 | 49 | 123 | 279 | 345 |
| game + Unity + Oxide items | 3,894 | 905 | 1,942 | 3,143 | 3,894 |

Greedy admission order (game items) is a sensible implementation order:

1. NoGiveNotices, Waypoints, Spawns, PathFinding, Welcomer, AdminPanel, InstantCraft, BuildingActions, InfoPanel,
   TimeOfDay, StackSizeController, GatherManager, AutoDoors, BlueprintManager, BlueprintShare, AdminHammer,
   SignArtist, AutomatedEvents, BGrade, BuildingGrades, ServerRewards, ZLevelsRemastered, ImageLibrary,
   QuickSmelt, FurnaceSplitter (50%).
2. Then ChestStackMultiplier … Vanish, ZoneManager, HumanNPC, AdminRadar (80%).
3. Then XPerience, Backpacks, VehicleLicence, NTeleportation, BetterLoot, TruePVE, DangerousTreasures,
   RaidableBases, CopyPaste.

The median plugin uses 85 game items. RaidableBases alone uses 1,211.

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

## Effort estimate

These are engineer-weeks for one experienced developer. Ranges reflect unknowns, not padding. Per-member costs
assume the underlying behaviour is already ported in rsf-server. Where it isn't, the proxy waits on the port, and
that wait is the dominant term for the long tail.

| layer | scope (measured) | estimate | reasoning |
|---|---|---|---|
| Runtime host | CoreCLR via hostfxr in rsf-server, `UnmanagedCallersOnly` entry points, collectible AssemblyLoadContext per plugin (hot reload), in-process Roslyn with Oxide's reference set, sim-thread-only execution, exception isolation | 3–4 wk | Well-trodden .NET hosting; Roslyn compile is ~100 lines. Risk is lifecycle/unload bugs, not size. |
| Oxide framework | 390 Oxide items; 74 types | 3–5 wk reusing Oxide (10–14 wk clean-room) | Oxide.Core/Common are MIT and target netstandard2.0. Config, data, lang, permissions, timers, plugin manager, CallHook and Covalence come along unchanged. Rewrite Oxide.CSharp's out-of-process compiler bridge (in-proc Roslyn) and Oxide.Unity's tick source. Oxide.Rust (RustCore, Covalence provider, CUI helpers) compiles against the stand-in, so its cost lands in the proxies. Server prerequisite: CUI (`CommunityEntity` AddUI/DestroyUI RPCs; 17 plugins), which rsf-server lacks today. |
| Game proxies | 784 types / 2,190 behavioural members (100%); 157 / 421 (50%); 364 / 916 (80%) | generator + identity 4–6 wk; 50% tier +4–6 wk; 80% tier +6–8 wk; 95% +8–12 wk | Generate the stand-in Assembly-CSharp from the install's metadata (Cecil): every type and member, all public, fields as properties, bodies defaulting to a "not implemented: X" throw. The load-time check is modscan itself, run per plugin to list missing members before load. Identity is the hard core: one proxy per entity/Item/ItemContainer (plugins key dictionaries on them and compare with `==`), Unity-style destroyed-null semantics (`IsDestroyed`, `== null`), and `Pool.Get/Free`. After that, ~0.5 h per data accessor and 2–8 h per behavioural method over an existing port. |
| Unity shim | 358 items, 68 types | 7–11 wk | Value types (`Vector3`, `Quaternion`, `Mathf`, `Color`, `Bounds`, `Ray`, `Random`), written from spec, 1–2 wk. GameObject/Component/Transform over ECS transforms plus MonoBehaviour lifecycle (Awake/Update/FixedUpdate/OnDestroy), `Invoke`/`InvokeRepeating`, coroutines: 3–4 wk. `Physics.*` queries over rsf-physics: 1–2 wk. Trigger colliders with `OnTriggerEnter/Exit` (ZoneManager, which TruePVE and others build on): 2–3 wk. |
| Harmony routing | 163 targets, 84% prefix/postfix, 118 skipping prefixes, 85 dynamic targets | 4–7 wk | Harmony 2 (MIT) runs on CoreCLR and patches the *stand-in* method. The Rust side needs one cheap `if patched(site)` branch per ported function, generated from `/// port:` tags (tools/porttags), which jumps into the stand-in thunk. Harmony then runs prefix → original (thunk back into Rust, re-entrancy guarded) → postfix, so skip/`__result`/ref args come for free. Extra work: precompiled HarmonyMods use `ldfld`/`stfld` on game fields, so rewrite them to accessor calls with Cecil at load (1–2 wk). Transpilers stay out (they would see thunk IL). |

**Total to cover 80% of the top 50 drop-in: ~27–40 engineer-weeks** (host 3–4, Oxide 3–5, proxies 14–20, Unity
7–11). Harmony routing for the 80% of vanilla HarmonyMods that are prefix/postfix-only adds 4–7 weeks
(31–47 in all), plus whatever ports their targets need.

## Recommended order

1. **Make modscan the compatibility gate.** Before writing a proxy, every plugin gets a missing-member report
   against the stand-in. Pick work by the greedy order above.
2. **Host, Roslyn compile and Oxide.Core reuse, plus the framework-only hooks.** These are `Init`, `Loaded`,
   `OnServerInitialized`, `Unload`, `LoadDefaultConfig` and `LoadDefaultMessages`. None needs a game site, and
   they cover 72–94% of plugins. Generate the stand-in with throwing bodies at the same time.
3. **Core proxies.** In order: `BasePlayer`, `BaseNetworkable`, `BaseEntity`, `ItemDefinition`, `Item`,
   `ItemManager`, `Network.Networkable`/`Connection`, `Facepunch.Pool`, `ItemContainer`, `BaseCombatEntity`,
   `PlayerInventory`, `ConsoleSystem.Arg`. Add Unity value types and `Component.transform`/`Transform.position`
   alongside.
4. **First hook sites,** by plugin count, all but three already ported:
   - `BasePlayer.PlayerInit` (OnPlayerConnected)
   - `ServerMgr.OnDisconnected` (OnPlayerDisconnected)
   - `ServerMgr.OpenConnection` (OnServerInitialized)
   - `SaveRestore.DoAutomatedSave` (OnServerSave)
   - `SaveRestore.Load` (OnNewSave)
   - `BaseNetworkable.Kill` (OnEntityKill)
   - `BaseNetworkable.Spawn` (OnEntitySpawned)
   - `BaseCombatEntity.Hurt`/`OnAttacked` (OnEntityTakeDamage)
   - `BasePlayer.EndSleeping` (OnPlayerSleepEnded)
   - `BaseCombatEntity.Die` (OnEntityDeath)
   - `ServerMgr.Shutdown` (OnServerShutdown)
   - the `CanLootEntity`/`OnLootEntity` family
   - `BasePlayer.RespawnAt`
   - `CollectibleEntity.DoPickup`
   - `ResourceDispenser.GiveResourceFromItem`/`AssignFinishBonus`
   - `Planner.DoBuild`
   - `BasePlayer.StartSleeping`
   - chat/console (`ConsoleSystem.Internal`, `ConVar.Chat.sayImpl`, also the most-patched Harmony targets)

   49 hooks cover 50% of plugins and 123 cover 80%. Feed Oxide's `Subscribe`/`Unsubscribe` (used by 29
   plugins) into a Rust-side bitset, so an unsubscribed site costs one branch.
5. **Server prerequisites and Unity behaviour:** CUI RPCs, then GameObject/MonoBehaviour/Invoke/coroutines, then
   physics queries, then triggers.
6. **Harmony routing** with generated sites, validated on the vanilla sample (start with the single-patch Grimm
   mods and Facepunch's GatherManager).
7. **Long tail in greedy order.** RaidableBases, CopyPaste, DangerousTreasures and TruePVE come last; each one is
   effectively a project of its own.

## Risks

- **Boundary performance.**
  - Every proxy member access is a Rust call: 9,113 `BasePlayer` references across the 50 plugins, and 14
    plugins walk `BaseNetworkable.serverEntities`. Per-call cost is small (function pointer, no marshalling of
    blittable ids). The real costs are proxy allocation and lookup, and Oxide's `object[]`-boxing `CallHook` on
    hot hooks (`OnEntityTakeDamage`).
  - Mitigations: a stable proxy cache keyed by net id, the subscription bitset (no crossing when nobody
    listens), and batching only where a hook is per-tick.
  - A CoreCLR GC pause runs on the sim thread, so measure it with the biggest plugins loaded.
- **Field-write sync.**
  - Writes must land in the ECS immediately and mark nothing that vanilla wouldn't. Vanilla needs an explicit
    `SendNetworkUpdate` (17 plugins call `SendNetworkUpdateImmediate`), so the proxy must not auto-send.
  - Writes to shared definitions (`ItemBlueprint`, `ItemDefinition`) require our data to be mutable at runtime.
  - Precompiled HarmonyMods need IL rewriting for field access.
  - ref/out and in-place struct mutation are the only source-level breaks; ref/out is measured (4 plugins),
    struct mutation is not.
- **Determinism.** Plugins add non-replayable behaviour to the sim thread, so replay, regress and gate runs must
  stay plugin-free.
- **API drift.** Plugins track the current Facepunch API (CS1061 drift is already visible on 17 plugins against
  26139947). The stand-in is generated per build, like other build-pinned outputs.
- **Licensing (note only, no conclusions).**
  - Oxide.Core/Rust/CSharp/Unity/Common and Harmony are MIT; reuse carries a notice requirement.
  - The stand-in mirrors Facepunch's and Unity's API surface (names and signatures). Generating it at install
    time from the user's own assemblies, as the project does for other extracted data, avoids shipping it, but
    whether reimplementing an API surface is permitted is an open legal question.
  - Unity's C# reference source is published under a reference-only licence, so the shim must be written from
    documentation, not copied.
  - umod plugin licences vary per plugin; we only read them, and nothing third-party is committed.

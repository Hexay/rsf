# Harmony routing and plugin calls

Part of `docs/server/PLUGINS.md`.

## Harmony routing

A ported method whose vanilla method a plugin patched runs the patched stand-in method, so
prefixes (skips, `ref` arguments) and postfixes run around our port:
- `rsf_plugins::sites::Site` lists the routable methods by key `Type.Method(ParamType,…)` (CLR
  names). After each frame `RsfHost/Routing.cs` reports `Harmony.GetAllPatchedMethods()` keys
  through `hook_subscribed`; a known key sets the site's `patched` bit.
- The port (e.g. `entity::antihack::teleport`) asks `plugins::route::<site>` first: unpatched, that
  is one load and branch. Patched, `PluginHost::routed` calls `Routing.Invoke`, which calls the
  stand-in method on the instance's proxy.
- The stand-in body (`dotnet/Standin/Impl/Routed.cs`, `NoInlining` so the detour holds) hands the
  arguments the prefixes left to `Bridge.Original` → `HostApi.original`. Inside its own routed
  call this runs the unrouted port (`*_unrouted`) at once, on the world the port holds; the
  instance's proxy is then refreshed, so postfixes see the result. A plugin calling the method
  itself queues the port (`Effects::calls`, applied after the call).
- A routed call inside another managed call (a hook) is not routed: the port runs as is. Inside
  a routed body it is (below). Plugin position writes use `teleport_unrouted` (a field write runs no patch).
- `RouteAbi` slots per site: `plugins/route.rs` and `Routing.cs`. `ret` (f64) carries a result
  both ways. `routed` returns `None` when the managed call threw: the port then runs its body.
- A site's kind (`sites!`) decides what `original` does:
  - `Call`: inside its own routed call the port runs at once; a plugin's own call is queued.
  - `Query`: the port runs at once, also for a plugin's own call; the result goes back in `ret`.
  - `Gate`: the caller passes its body as a closure (`plugins::route_gate::gate`); inside its own
    routed call the stand-in body runs that closure with the slots the prefixes left (`ret = 1`).
    A plugin's own call is queued and rebuilt from the slots. The rebuild is lossy: an
    `EffectNetwork.Send` loses broadcast/targets; `Item.SetItemOwnership` is a no-op (the item is
    not in the world).
- Order is Harmony's for every own routed call: prefixes, our body, postfixes (which see
  `__result`, the arguments as the prefixes left them and the world after the body; the proxies
  of the instance and the entity arguments are re-read). A skipping prefix still runs the
  postfixes. Before the body, RsfHost flushes the prefixes' proxy writes and the server applies
  what they queued (`View::own_body`), so the body sees them.
- Hooks inside a body the server runs at once (own routed calls, a plugin's own Query) fire:
  the host is lent for that body (`PluginHost::lent`), and a routed site reached there routes
  too. A plugin's own Call or Gate is still queued, so its postfixes run before our port.

| site | kind | ours | patched by |
|---|---|---|---|
| BasePlayer.Teleport(Vector3) | Call | `entity::antihack::teleport` | Vanish (prefix: vanished players move without the original) |
| BaseEntity.SignalBroadcast(Signal,string,Connection,string,float) | Call | `guns::broadcast::signal_broadcast_with_fallback` | Vanish (prefix: drops a vanished player's signals) |
| EffectNetwork.Send(Effect,EntityNetworkRange) | Gate | `combat::effects::send` | Vanish (prefix: hides a vanished player's effects) |
| Item.SetItemOwnership(BasePlayer,Phrase) | Gate | `item_create::set_ownership_by` | Vanish (prefix: no ownership while vanished) |
| BasePlayer.CanBeLooted(BasePlayer) | Query | `persist::sleeper_loot::can_be_looted` | Vanish (postfix: a vanished player is not lootable) |
| ItemCrafter.GetScaledDuration(ItemBlueprint,float,bool) (static) | Query | `craft::update::scaled_duration` at ServerUpdate | GatherManager, InstantCraft HarmonyMods (postfix: craft time) |
| CollectibleEntity.DoPickup(BasePlayer,bool) | Call | `loot::pickup::collectible_pickup` | GatherManager HarmonyMod (prefix: pickup yield) |
| ResourceDispenser.GiveResourceFromItem(BasePlayer,ItemAmount,float,float,AttackEntity) | Gate | `gather::resource::do_gather` between `Dispenser::pick` and `give_picked` | GatherManager (a transpiler: not served) |
| ResourceDispenser.AssignFinishBonus(BasePlayer,float,AttackEntity) | Gate | `gather::resource::do_gather` finish branch | GatherManager (a transpiler: not served) |
| Chat.sayImpl(ChatChannel,Arg) (static) | Gate | `conn::chat_say::say_impl` | Auxide, ChatFilter (prefixes: read or drop a line) |
| Chat.Broadcast(string,string,string,ulong) (static) | Call | `conn::chat::broadcast` | Auxide (prefix: OnServerMessage) |
| BasePlayer.PlayerInit(Connection) | Gate | `entity::player::player_init` | GatherManager (postfix), NoSteam (prefix), RustServerMetrics (a transpiler: not served) |
| SaveRestore.DoAutomatedSave(bool) | Gate | `persist::do_automated_save` (`server.save`, the save interval, shutdown) | Auxide, NoSteam, CustomSave (prefixes) |
| SaveRestore.Load(string,bool) (static) | Query | replayed at plugin boot (`plugins::route_server::boot_load`) | Auxide (prefix: OnNewSave) |
| Bootstrap.StartupShared() | Query | replayed at plugin boot before Load; a no-op body (the host's items are up) | CustomGenerator, Auxide, grimm.UnlockTier1 HarmonyMods; ChatFilter, NoWorkbench, StackSizeManager (prefix/postfix: boot init) |
| ServerMgr.OpenConnection(bool) | Query | replayed at plugin boot after Load; a no-op body | CustomGenerator, NoGibs, ZeroPopFPSLimit HarmonyMods (postfix: server up) |
| BaseCombatEntity.Die(HitInfo) | Gate | `combat::hurt::die`, a player's `wounded::base_die`; a plugin's own call: `combat::hurt_call::die_call` (initiator only) | RaidRustPlus (postfix), Auxide (a transpiler: not served) |
| BasePlayer.OnDisconnected() | Gate | `conn::on_disconnected` (OnPlayerDisconnected + teardown) | ZeroPopFPSLimit (postfix) |
| BasePlayer.ShouldDropActiveItem() | Query | `combat::wounded::die` | NoActiveItemDrop (prefix), NoWeaponDrop (a transpiler: not served) |
| Chat.say(Arg) (static) | Gate | `conn::chat_say::say` (`chat.say`; its body is the routed sayImpl) | grimm.Spawns, grimm.DiscordLinks (prefixes: chat commands) |
| Chat.BroadcastPlayerAction(BasePlayer,string) and (BasePlayer,string,BasePlayer,string) (static) | Call | `conn::chat::broadcast_player_action{,2}` | grimm.HideAdminActions (prefixes: drop "gave" lines) |
| BaseMountable.MountPlayer(BasePlayer) | Gate | `vehicle::mount::mount_player`; a plugin's own call mounts at the seat's anchor | Auxide (prefix/postfix: CanMount/OnMounted) |
| BaseOven.SVSwitch(RPCMessage) | Gate | `base::oven::sv_switch` | Auxide (prefix/postfix: CanToggleSwitch/OnToggleSwitch) |
| BaseOven.get_CanRunWithNoFuel() | Query | `rsf_deploy::ovens::can_run_with_no_fuel` (BaseOven's own; Stove, Composter, ElectricOven overrides are not routed) | NightLantern (prefix: lanterns burn without fuel) |
| Cow.TryMilk(BasePlayer) | Gate | `livestock::milk::try_milk`; the body reads `MilkCooldown` as the prefixes left it (`f[0]`); `__result` = the body ran | BetterLoot (prefix sets MilkCooldown, postfix restores it) |
| Cow.MilkedAmount() | Query | `livestock::milk::milked_amount_unrouted` inside TryMilk's body | BetterLoot (postfix: production amount) |
| GrowableEntity.RPC_PickFruit / RPC_TakeClone / RPC_RemoveDying(RPCMessage) | Gate | `farming::rpc::on_rpc` (EatFruit unrouted) | AutoPlant (prefixes call the `*All` form and skip) |
| GrowableEntity.RPC_PickFruitAll / RPC_TakeCloneAll / RPC_RemoveDyingAll(RPCMessage) | Call | `farming::rpc::run_unrouted` | AutoPlant |

The chat, PlayerInit and save sites are gates because their bodies need the caller's locals; the
hooks inside them (IOnPlayerChat, IOnPlayerConnected, OnServerSave) fire between the prefixes and
the postfixes. Test: `tests/plugins/routes.rs` (`rsf.order`), the dispenser's in
`tests/plugins/harmony.rs`. PlayerInit's
proxy is the player's by user id (`Entities.Player`) and takes the connection's name. Load runs
before plugins in vanilla but after the world loaded here: patches see the call and its result
(`Persist::loaded`), and a prefix's skip changes nothing.

A gate reached in its own routed call hands back the slots its prefixes left (`PluginHost::routed`
copies them into the caller's `Route`): the dispenser gates read gatherDamage/destroyFraction and
the bonus fraction from there. Their ResourceDispenser is a component added to the entity proxy
on first use. Transpilers never reach our ports: stand-in bodies are not vanilla's IL.

SVSwitch's `RPCMessage` carries the player, its connection and a one-byte `read` holding the bit
(the server read it already: our body uses its own; a plugin's own call reads `msg.read`). Test:
`tests/plugins/harmony_more.rs`.

Not routed: methods with a list or string result (`BaseNetworkable.GetConnectionsWithin`,
`Chat.GetNameColor`), `object[]` arguments (`ConsoleNetwork.SendClientCommand`), methods with no
single port (`StorageContainer.CanOpenLootPanel`, `PlayerCorpse.OnStartBeingLooted`), RPCs whose
prefab no test fixture holds (`ElectricSwitch.RPC_Switch`) and unported targets (BetterLoot's
dispensers, HumanNPC's `IsBot`). BetterLoot's other livestock patches (Sheep, TryGetYield, the
Save/Load/TransferStateTo timer fields, StartDungTimer) are not routed: Sheep.Shear is unported, the
rest change data our save does not carry. Tests: `tests/plugins/harmony_more.rs` `no_fuel`,
`milk` (the fixture's cow is vanilla's prefab id: proxy types come from the real entities.json),
`pick`.

Proxy types: RsfHost `Entities.LoadPrefabs` resolves truth's type by simple name (truth drops
namespaces: `Cow` is `Rust.Ai.Gen2.Cow`), else the nearest concrete `typeChain` entry.

Top-500 Harmony users by downloads (each target is one plugin's): BetterLoot (11), HumanNPC (33,
IsBot), NoGreen (62, GetNameColor: a string result), Inbound (70, satellite: unported),
NightLantern (81), RemoveAnimalsAI (89, AI: no brains here), AutoPlant (209, routed above),
PowerlessElectronics (455, a transpiler).

Harmony is Lib.Harmony 2.4.2 (2.3.x threw on every patch under .NET 9+: abstract `LocalBuilder`).
Patches apply to stand-in methods, so they run when managed code calls them; server-side calls
reach them only at the routed sites above.

HarmonyMods: `<server>/HarmonyMods/*.dll` (the Oxide root's sibling) load at boot, before Oxide,
through vanilla's decompiled `HarmonyLoader` (`IHarmonyModHooks.OnLoaded`, `PatchAll`). Two members
differ (`Standin/Impl/HarmonyLoader.cs`): it drives the host's 0Harmony instead of a byte copy
of the install's, and `LoadAssembly` is vanilla's Cecil rename. Their patches land on stand-in
methods like a plugin's: managed callers see them, server code only at the routed sites above.
Vanilla's `harmony.load <name>` / `harmony.unload <name>` (ConVar.Harmony, admin only from a
client) run from the console through RsfHost's `Commands.HostOwned`. Of
137 patch targets in the HarmonyMods sample (`out/modscan/src/harmony`) none repeats in more than
two mods, so routing grows per target, not per mod.

## Plugin calls

Stand-in methods whose effect is the server's (`Standin/Impl/Calls.cs`) are sites too: the body
hands its arguments to `Bridge.Original`, the call is queued (`Effects::calls`) and
`plugins/calls.rs` runs our port after the managed call. Our own code does not route them.

| site | ours | notes |
|---|---|---|
| BaseEntity.SetParent(BaseEntity,uint,bool,bool) (+ the string-bone and bone-less overloads) | `children::parenting::set_parent`; a player: `parent::set_parent` | The proxy's `Transform` is parented at once (`Standin/Impl/Transform.cs`). An unspawned proxy's parent is applied at its `Spawn`: spawned at the world pose, then parented. A bone is the parent model's rest pose from truth `bones.json` (`truth::bones`: Model.FindBone, ReparentToTargetBone; a model-less parent such as a player is its root); the local pose sent is the bone's, the proxy's stays root-relative. The child's world pose follows its parent through the bone's rest pose (`children::parenting::BonePose`, `entity::bounds::level`); no skeleton is animated. |
| BaseCombatEntity.Hurt(float,DamageType,BaseEntity,bool) (+ `Hurt(float)`) | `combat::hurt_call::hurt_amount` | The type's `Hurt(HitInfo)`; the patrol heli and Bradley through their OnAttacked. `Hurt(HitInfo)` itself still throws. |
| BasePlayer.EndLooting(), PlayerLoot.Clear() | `loot::panel::clear` | |
| BasePlayer.EnsureDismounted() | `vehicle::mount::ensure_dismounted` | |
| BasePlayer.Die(HitInfo) | `combat::wounded::die` | The HitInfo is dropped: the initiator is `lastAttacker`. |
| BaseMountable.DismountPlayer(BasePlayer,bool) | `vehicle::dismount::dismount_player`, `dismount_player_lite` | Only when that player is mounted there; `lite` (route `i[0]`) leaves the seat in place: no dismount point, move or ForcePositionTo. |
| BaseOven.StartCooking(), StopCooking() | `base::oven::start_cooking` / `stop_cooking` | |
| BaseNetworkable.Kill(DestroyMode,bool) | `entity::kill::kill_mode` | The proxy is `IsDestroyed` (and its behaviours destroyed) at once; OnEntityKill fires at the server's kill. An unspawned proxy is only marked. |
| BasePlayer.CanBuild() | `privilege::lookup::can_build` | Query. |
| LootContainer.SpawnLoot(), PopulateLoot() | `loot::refresh::spawn_loot` / `loot::fill::populate_loot` | Queries: run at once, so the plugin reads the filled `inventory` in the same call. RsfHost first queues the plugin's edits of that container and the port applies them (`rsf_plugins::take_container_sets`); the mirror re-reads on next use. OnLootSpawn fires inside a plugin's own SpawnLoot (the host is lent to its body). |

`GameObject`/`Component.SendMessage`, `BroadcastMessage`, `SendMessageUpwards`
(`Standin/Impl/SendMessage.cs`) call the method on each live MonoBehaviour of the proxy's object
(no children: proxies have none).

`HeldEntity.GetItem` and `GetOwnerItem` find the owner's item whose `heldEntity` is this one
(`ItemInfo.held`; a held entity's proxy parent is its `Held.owner`);
`Item.GetHeldEntity` runs vanilla's body over it.

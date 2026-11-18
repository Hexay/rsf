using Oxide.Core;

namespace RsfHost;

/// Hooks of crates/rsf-server/src/plugins/world_hooks.rs (it says which slot holds what).
static unsafe class WorldHooks
{
    public static readonly HashSet<string> Names =
    [
        "OnLootPlayer", "OnStructureRotate", "OnDoorOpened", "OnTurretAuthorize", "OnSwitchToggle", "OnSwitchToggled",
        "CanHackCrate", "CanPickupLock", "OnStructureDemolish", "OnCodeEntered", "OnActiveItemChanged", "OnItemPickup",
        "OnGrowableGathered", "OnServerUserSet", "OnServerUserRemove", "OnTick", "OnItemDropped", "OnRunPlayerMetabolism",
        "OnRocketLaunched", "OnEventTrigger", "CanNetworkTo", "OnEntityEnter",
    ];

    public static object? Call(string hook, BaseNetworkable? target, BaseEntity? by, HookAbi* a)
    {
        switch (hook)
        {
            case "OnStructureDemolish":
                return Interface.CallHook(hook, target, by, a->I0 != 0);
            case "OnCodeEntered":
                return Interface.CallHook(hook, target, by, a->Text.ToString());
            case "OnActiveItemChanged":
                var p = target as BasePlayer;
                return Interface.CallHook(hook, p, PlayerHooks.OwnItem(p, a->Value), PlayerHooks.OwnItem(p, a->Value2));
            // (item, player, worldItem): the server passes the world item as the entity.
            case "OnItemPickup":
                return Item(a) is { } picked ? Interface.CallHook(hook, picked, by, target) : null;
            // (growable, item, player): amount and skin go back.
            case "OnGrowableGathered":
                if (Item(a) is not { } fruit) return null;
                var r = Interface.CallHook(hook, target, fruit, by);
                *a->Item = new HookItem { ItemId = a->Item->ItemId, Amount = fruit.amount, Skin = fruit.skin };
                return r;
            // RustCore's (steamId, group, name, notes, expiry): no entity; Text = "name\nnotes".
            case "OnServerUserSet":
                var t = a->Text.ToString().Split('\n', 2);
                var user = new ServerUsers.User
                {
                    steamid = a->Value, group = (ServerUsers.UserGroup)a->I0, username = t[0], notes = t.Length > 1 ? t[1] : "", expiry = (long)a->Value2,
                };
                // RustCore's OnServerUserRemove reads `users`: it mirrors the changes the server reports.
                (ServerUsers.users ??= new())[user.steamid] = user;
                return Interface.CallHook(hook, user.steamid, user.group, user.username, user.notes, user.expiry);
            case "OnServerUserRemove":
                var removed = Interface.CallHook(hook, a->Value);
                ServerUsers.users?.Remove(a->Value);
                return removed;
            // (item, worldEntity): the item carries the server's uid (Value).
            case "OnItemDropped":
                if (Item(a) is not { } dropped) return null;
                dropped.uid = new ItemId(a->Value);
                return Interface.CallHook(hook, dropped, target);
            case "OnRunPlayerMetabolism":
                return target is BasePlayer mp ? Interface.CallHook(hook, mp.metabolism, mp, a->Px) : null;
            case "OnTick":
                return Interface.CallHook(hook);
            case "OnEventTrigger":
                return Interface.CallHook(hook, EventPrefab(a));
            // (trigger, entity): Flag = the trigger's type (trigger_hooks.rs TriggerKind) on `target`.
            case "OnEntityEnter":
                return target is BaseEntity owner && Trigger(owner, a->Flag) is { } trigger ? Interface.CallHook(hook, trigger, by) : null;
            default:
                return Interface.CallHook(hook, target, by);
        }
    }

    /// The owner's trigger of `kind` (0 TargetTrigger, 1 TriggerHurtNotChild), added on first use.
    static TriggerBase? Trigger(BaseEntity owner, int kind)
    {
        switch (kind)
        {
            case 0:
                return owner.gameObject.GetComponent<TargetTrigger>() ?? owner.gameObject.AddComponent<TargetTrigger>();
            case 1:
                var hurt = owner.gameObject.GetComponent<TriggerHurtNotChild>() ?? owner.gameObject.AddComponent<TriggerHurtNotChild>();
                hurt.SourceEntity = owner;
                return hurt;
            default:
                return null;
        }
    }

    static readonly Dictionary<string, TriggeredEventPrefab> Events = new();

    /// One TriggeredEventPrefab per (schedule, target), kept as vanilla's schedule prefabs are
    /// (plugins FindObjectsOfType them). Text = "schedule path\ntarget path".
    static TriggeredEventPrefab EventPrefab(HookAbi* a)
    {
        var key = a->Text.ToString();
        if (!Events.TryGetValue(key, out var ev))
        {
            var t = key.Split('\n', 2);
            ev = new UnityEngine.GameObject(t[0]).AddComponent<TriggeredEventPrefab>();
            ev.targetPrefab = Prefabs.Ref(t.Length > 1 ? t[1] : "");
            Events[key] = ev;
        }
        ev.shouldBroadcastSpawn = a->Value != 0;
        ev.notificationType = (WorldNotificationConfig.NotificationType)a->Flag;
        return ev;
    }

    static Item? Item(HookAbi* a) =>
        a->Item == null ? null : ItemManager.CreateByItemID(a->Item->ItemId, Math.Max(1, a->Item->Amount), a->Item->Skin);
}

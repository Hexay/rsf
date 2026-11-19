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
        "OnRocketLaunched", "OnEventTrigger", "CanNetworkTo", "OnEntityEnter", "OnEntityLeave",
        "OnEntitySaved", "OnClientAuth", "OnPlayerSetInfo", "OnServerInformationUpdated",
    ];

    /// (connection, key, value): Value = the user id, Text = the key, Bytes = the value; the
    /// player's proxy connection once one exists.
    static object? SetInfo(HookAbi* a)
    {
        var conn = Players.ConnectionOf(a->Value) ?? new Network.Connection { userid = a->Value, ownerid = a->Value };
        var value = System.Text.Encoding.UTF8.GetString(a->Bytes, (int)a->BytesLen);
        return Interface.CallHook("OnPlayerSetInfo", conn, a->Text.ToString(), value);
    }

    /// (connection): Value = the user id, Text = its address, Bytes = the username; a plugin's
    /// change of it goes back in Bytes.
    static object? ClientAuth(HookAbi* a)
    {
        var name = System.Text.Encoding.UTF8.GetString(a->Bytes, (int)a->BytesLen);
        var conn = new Network.Connection { userid = a->Value, ownerid = a->Value, username = name, ipaddress = a->Text.ToString() };
        var r = Interface.CallHook("OnClientAuth", conn);
        var after = System.Text.Encoding.UTF8.GetBytes(conn.username ?? "");
        if (conn.username != name && after.Length <= (int)a->Value2)
        {
            after.CopyTo(new Span<byte>(a->Bytes, after.Length));
            a->BytesLen = (nuint)after.Length;
        }
        return r;
    }

    /// (entity, saveInfo): `by` = forConnection's player, Bytes = the ProtoBuf.Entity; a plugin's
    /// edit goes back in Bytes (room: Value2 bytes).
    static object? EntitySaved(BaseNetworkable? target, BaseEntity? by, HookAbi* a)
    {
        if (target == null || (by as BasePlayer)?.Connection is not { } conn) return null;
        var msg = ProtoBuf.Entity.Deserialize(new ReadOnlySpan<byte>(a->Bytes, (int)a->BytesLen).ToArray());
        var before = msg.ToProtoBytes();
        var info = new BaseNetworkable.SaveInfo { msg = msg, forConnection = conn, forDisk = false };
        var r = Interface.CallHook("OnEntitySaved", target, info);
        var after = msg.ToProtoBytes();
        if (!after.AsSpan().SequenceEqual(before) && after.Length <= (int)a->Value2)
        {
            after.CopyTo(new Span<byte>(a->Bytes, after.Length));
            a->BytesLen = (nuint)after.Length;
        }
        return r;
    }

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
            case "OnTick" or "OnServerInformationUpdated":
                return Interface.CallHook(hook);
            case "OnEventTrigger":
                return Interface.CallHook(hook, EventPrefab(a));
            // (trigger, entity): Flag = the trigger's type (trigger_hooks.rs TriggerKind) on `target`.
            case "OnEntitySaved":
                return EntitySaved(target, by, a);
            case "OnClientAuth":
                return ClientAuth(a);
            case "OnPlayerSetInfo":
                return SetInfo(a);
            case "OnEntityEnter":
            case "OnEntityLeave":
                if (a->Flag >= 4)
                    return target is BaseEntity entrant && WorldTrigger(a) is { } zone ? Interface.CallHook(hook, zone, entrant) : null;
                return target is BaseEntity owner && Trigger(owner, a->Flag) is { } trigger ? Interface.CallHook(hook, trigger, by) : null;
            default:
                return Interface.CallHook(hook, target, by);
        }
    }

    /// The owner's trigger of `kind` (trigger_hooks.rs TriggerKind), added on first use.
    static TriggerBase? Trigger(BaseEntity owner, int kind)
    {
        switch (kind)
        {
            case 0:
                return Own<TargetTrigger>(owner);
            case 1:
                var hurt = Own<TriggerHurtNotChild>(owner);
                hurt.SourceEntity = owner;
                return hurt;
            case 2:
                var bench = Own<TriggerWorkbench>(owner);
                bench.parentBench = owner as Workbench;
                return bench;
            case 3:
                return Own<TriggerParent>(owner);
            default:
                return null;
        }
    }

    static readonly Dictionary<(int, ulong), TriggerBase> WorldTriggers = new();

    /// An entity-less trigger (Flag 4 radiation, 5 safe zone; Value = its index), made once at its
    /// centre (Px..Pz).
    static TriggerBase? WorldTrigger(HookAbi* a)
    {
        var key = (a->Flag, a->Value);
        if (WorldTriggers.TryGetValue(key, out var t)) return t;
        var go = new UnityEngine.GameObject(a->Flag == 4 ? "TriggerRadiation" : "TriggerSafeZone");
        go.transform.position = new UnityEngine.Vector3(a->Px, a->Py, a->Pz);
        t = a->Flag switch
        {
            4 => go.AddComponent<TriggerRadiation>(),
            5 => go.AddComponent<TriggerSafeZone>(),
            _ => null,
        };
        if (t != null) WorldTriggers[key] = t;
        return t;
    }

    static T Own<T>(BaseEntity owner) where T : UnityEngine.Component =>
        owner.gameObject.GetComponent<T>() ?? owner.gameObject.AddComponent<T>();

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

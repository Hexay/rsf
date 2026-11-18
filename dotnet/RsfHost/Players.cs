using Oxide.Core;
using Rsf.Standin;

namespace RsfHost;

/// BasePlayer proxies by user id, created on first sight (connect, chat or console) and kept for
/// the process, as vanilla keeps sleepers. Connected ones are in BasePlayer.activePlayerList.
static class Players
{
    static readonly Dictionary<ulong, BasePlayer> byId = new();

    public static Network.Connection? ConnectionOf(ulong id) => byId.TryGetValue(id, out var p) ? p.Connection : null;

    /// The caller's proxy, refreshed from its server entity (position, flags, group…).
    public static BasePlayer Of(Caller c)
    {
        var p = Proxy(c);
        if (Host.Player(c.UserId) is { } e) Entities.Of(e);
        return p;
    }

    static BasePlayer Proxy(Caller c)
    {
        if (byId.TryGetValue(c.UserId, out var p))
        {
            p.Connection.authLevel = (uint)Math.Max(c.AuthLevel, 0);
            return p;
        }
        var conn = new Network.Connection
        {
            userid = c.UserId, ownerid = c.UserId, username = c.UserName,
            authLevel = (uint)Math.Max(c.AuthLevel, 0), connected = true, active = true,
        };
        p = new BasePlayer(default(Chain))
        {
            userID = c.UserId, UserIDString = c.UserId.ToString(), displayName = c.UserName, name = c.UserName,
            net = new Network.Networkable(default(Chain)) { connection = conn },
        };
        conn.player = p;
        AttachParts(p);
        byId[c.UserId] = p;
        return p;
    }

    /// The player prefab's child components vanilla's BasePlayer finds on itself (metabolism, inventory with
    /// its three containers). Truth has no serialized values for them: vanilla's field initializers, then the
    /// server's values (PlayerSync).
    public static void AttachParts(BasePlayer p)
    {
        var go = p.gameObject;
        p.metabolism = (PlayerMetabolism)go.Attach(new PlayerMetabolism(default(Chain)));
        var inv = (PlayerInventory)go.Attach(new PlayerInventory(default(Chain)));
        inv.containerMain = new ItemContainer { capacity = 24, playerOwner = p };
        inv.containerBelt = new ItemContainer { capacity = 6, playerOwner = p };
        inv.containerWear = new ItemContainer { capacity = 8, playerOwner = p };
        // TODO: mirror the open loot panel; it is always empty here.
        inv.loot = (PlayerLoot)go.Attach(new PlayerLoot(default(Chain)));
        // Its queue mirrors the server's (PlayerSync.RefreshCrafting).
        inv.crafting = (ItemCrafter)go.Attach(new ItemCrafter(default(Chain)));
        inv.crafting.owner = p;
        // port: PlayerInventory.ServerInit (crafting sources).
        inv.crafting.containers.Add(inv.containerMain);
        inv.crafting.containers.Add(inv.containerBelt);
        p.inventoryValue ??= new HiddenValue<PlayerInventory>();
        p.inventoryValue.Set(inv);
        // bodyRotation follows the server's at each refresh (Entities.Refresh).
        var eyes = (PlayerEyes)go.Attach(new PlayerEyes(default(Chain)));
        eyes.bodyRotation = UnityEngine.Quaternion.identity;
        p.eyesValue ??= new HiddenValue<PlayerEyes>();
        p.eyesValue.Set(eyes);
    }

    /// Every connected proxy from its server entity (Driver.Frame): FindByID or activePlayerList readers between
    /// frames see this frame's state at worst.
    public static void RefreshAll()
    {
        foreach (var (id, p) in byId)
            if (p.rsfConnected && Host.Player(id) is { } e)
            {
                Entities.Of(e);
                BaseEntity.Query.Server?.MovePlayer(p);
            }
    }

    public static string? Name(ulong userId) => byId.TryGetValue(userId, out var p) ? p.displayName : null;

    /// A player seen only as an entity (a hook argument): known proxy, else a sleeper's.
    public static BasePlayer OfId(ulong userId)
    {
        if (byId.TryGetValue(userId, out var p)) return p;
        p = Proxy(new Caller("", userId, userId.ToString(), 0, Caller.Client, 0));
        BasePlayer.sleepingPlayerList.Add(p);
        return p;
    }

    /// IOnUserApprove (ConnectionAuth.OnNewConnection after the auth level): Oxide's groups and
    /// covalence join, CanClientLogin/CanUserLogin, OnUserApprove(d). True = refused; the
    /// ConnectionAuth.Reject reason, if one was given, is the reply.
    public static bool Approve(Caller c)
    {
        var conn = new Network.Connection
        {
            userid = c.UserId, ownerid = c.UserId, username = c.UserName,
            authLevel = (uint)Math.Max(c.AuthLevel, 0), ipaddress = c.Line,
        };
        ConnectionAuth.rsfApproving = conn;
        ConnectionAuth.rsfRejected = null;
        try
        {
            if (Interface.CallHook("IOnUserApprove", conn) == null) return false;
            if (ConnectionAuth.rsfRejected is { } reason) Host.Reply(reason);
            return true;
        }
        finally
        {
            ConnectionAuth.rsfApproving = null;
        }
    }

    public static void Connected(Caller c)
    {
        var p = Of(c);
        p.rsfConnected = true;
        p.Connection.connected = true;
        p.Connection.ipaddress = c.Line;
        BasePlayer.sleepingPlayerList.Remove(p);
        BasePlayer.activePlayerList.Add(p);
        BaseEntity.Query.Server?.AddPlayer(p);
        Interface.CallHook("IOnPlayerConnected", p);
    }

    public static void Disconnected(Caller c)
    {
        if (!byId.TryGetValue(c.UserId, out var p) || !p.rsfConnected) return;
        Interface.CallHook("OnPlayerDisconnected", p, c.Line);
        p.rsfConnected = false;
        p.Connection.connected = false;
        BasePlayer.activePlayerList.Remove(p);
        BaseEntity.Query.Server?.RemovePlayer(p);
        BasePlayer.sleepingPlayerList.Add(p);
    }
}

using Oxide.Core;
using Rsf.Standin;

namespace RsfHost;

/// BasePlayer proxies by user id, created on first sight (connect, chat or console) and kept for
/// the process, as vanilla keeps sleepers. Connected ones are in BasePlayer.activePlayerList.
static class Players
{
    static readonly Dictionary<ulong, BasePlayer> byId = new();

    public static BasePlayer Of(Caller c)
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
        byId[c.UserId] = p;
        return p;
    }

    /// A player seen only as an entity (a hook argument): known proxy, else a sleeper's.
    public static BasePlayer OfId(ulong userId)
    {
        if (byId.TryGetValue(userId, out var p)) return p;
        p = Of(new Caller("", userId, userId.ToString(), 0, Caller.Client, 0));
        BasePlayer.sleepingPlayerList.Add(p);
        return p;
    }

    public static void Connected(Caller c)
    {
        var p = Of(c);
        p.rsfConnected = true;
        p.Connection.connected = true;
        p.Connection.ipaddress = c.Line;
        BasePlayer.sleepingPlayerList.Remove(p);
        BasePlayer.activePlayerList.Add(p);
        Interface.CallHook("IOnPlayerConnected", p);
    }

    public static void Disconnected(Caller c)
    {
        if (!byId.TryGetValue(c.UserId, out var p) || !p.rsfConnected) return;
        Interface.CallHook("OnPlayerDisconnected", p, c.Line);
        p.rsfConnected = false;
        p.Connection.connected = false;
        BasePlayer.activePlayerList.Remove(p);
        BasePlayer.sleepingPlayerList.Add(p);
    }
}

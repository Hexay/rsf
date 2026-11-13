using Network;

namespace RsfHost;

/// The stand-in's `Net.sv`: vanilla's own NetWrite code (ClientRPC, CUI's AddUI/DestroyUI…) builds each
/// packet; `ProcessWrite` hands the bytes and the recipients' SteamIDs to the server, which sends them.
sealed class NetServer : Server
{
    /// `rsf.community`: the server's CommunityEntity net id (plugins/net.rs), which CUI sends through.
    public static void Install(Dictionary<string, string> info)
    {
        // Send() would queue to a write thread; the server takes the packet on this call instead.
        BaseNetwork.Multithreading = false;
        Net.sv = new NetServer();
        Rsf.Standin.Bridge.SendSnapshot = Host.SendSnapshot;
        if (!info.TryGetValue("rsf.community", out var s) || !ulong.TryParse(s, out var id)) return;
        // plugin-load has no world: a detached proxy with the id stands in.
        CommunityEntity.ServerInstance = Entities.Find(id) as CommunityEntity
            ?? new CommunityEntity(default(Rsf.Standin.Chain)) { net = new Networkable { ID = new NetworkableId(id) } };
    }

    public override bool IsConnected() => true;

    public override void ProcessWrite(NetWrite write)
    {
        var users = new ulong[write.connections.Count];
        for (var i = 0; i < users.Length; i++) users[i] = write.connections[i]?.userid ?? 0;
        var (buffer, length) = write.GetBuffer();
        Host.SendPacket(users, buffer.AsSpan(0, length), (byte)write.method, (byte)write.priority, (byte)write.channel);
        write.RemoveReference();
    }

    public override void Disconnect(Connection cn) { }

    public override void Kick(Connection cn, string message, bool logfile = false) =>
        Host.RunConsole(ConsoleSystem.BuildCommand("kick", cn.userid.ToString(), message));
}

/// Proxies' `net.group`: one Group per server group id, its subscribers (the players' Connections) re-read from
/// the server once per managed call that sees it, so `RpcTarget.NetworkGroup` ClientRPCs reach them.
static class NetGroups
{
    static readonly Dictionary<uint, (Network.Visibility.Group Group, int Epoch)> groups = new();
    /// Bumped per managed call (Entry.Guard).
    public static int Epoch;

    public static Network.Visibility.Group? Of(uint id)
    {
        if (id == EntityInfo.NoGroup) return null;
        if (groups.TryGetValue(id, out var g) && g.Epoch == Epoch) return g.Group;
        var group = g.Group ?? new Network.Visibility.Group(null, id);
        group.subscribers ??= new List<Connection>();
        group.subscribers.Clear();
        foreach (var user in Host.GroupSubscribers(id))
            if (Players.OfId(user).Connection is { } c) group.subscribers.Add(c);
        groups[id] = (group, Epoch);
        return group;
    }
}

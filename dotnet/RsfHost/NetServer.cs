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

using Oxide.Core;

namespace RsfHost;

/// Console and chat lines into Oxide, the way the patched game feeds them
/// (research/plugins-oxide-recon.md § 5): console through IOnServerCommand then
/// ConsoleSystem.Index.Server; chat through IOnPlayerChat.
static class Commands
{
    /// Server-console replies: Oxide's console player answers through Interface.Oxide.LogInfo.
    static List<string>? capture;

    public static void OnLog(string line)
    {
        if (capture == null) return;
        var i = line.IndexOf("[Info] ", StringComparison.Ordinal);
        if (i >= 0) capture.Add(line[(i + 7)..]);
    }

    /// True when a plugin command ran or a plugin blocked the line; false = the server's to run.
    public static bool Console(Caller c)
    {
        var option = c.Source switch
        {
            Caller.Client => ConsoleSystem.Option.Server.FromConnection(Players.Of(c).Connection),
            Caller.Rcon => ConsoleSystem.Option.Server.FromRconConnection(0, "", c.UserName),
            _ => ConsoleSystem.Option.Unrestricted,
        };
        var arg = new ConsoleSystem.Arg(option, c.Line);
        var plugin = arg.cmd?.Call != null && !ServerConvars.Owns(arg.cmd);
        // Vanilla commands live in Rust: a stand-in Command carries the name for OnServerCommand.
        arg.cmd ??= Placeholder(c.Line);
        if (Interface.CallHook("IOnServerCommand", arg) is bool) return true;
        var call = plugin ? arg.cmd.Call : HostOwned.GetValueOrDefault(arg.cmd.FullName);
        if (call == null) return false;
        if (c.Source == Caller.Client && !arg.cmd.ServerUser && !((arg.cmd.ServerAdmin || !plugin) && arg.IsAdmin)) return false;
        capture = c.Source == Caller.Client ? null : new List<string>();
        try
        {
            call(arg);
        }
        finally
        {
            foreach (var line in capture ?? []) Host.Reply(line);
            capture = null;
        }
        if (!string.IsNullOrEmpty(arg.Reply)) Host.Reply(arg.Reply);
        return true;
    }

    /// Vanilla server commands whose state is the host's (ServerVars: admin only from a client).
    static readonly Dictionary<string, Action<ConsoleSystem.Arg>> HostOwned = new()
    {
        ["harmony.load"] = ConVar.Harmony.Load,
        ["harmony.unload"] = ConVar.Harmony.Unload,
    };

    static ConsoleSystem.Command Placeholder(string line)
    {
        var name = line.Trim().Split(' ', 2)[0].ToLowerInvariant();
        if (!name.Contains('.')) name = "global." + name;
        var dot = name.IndexOf('.');
        return new ConsoleSystem.Command { Parent = name[..dot], Name = name[(dot + 1)..], FullName = name };
    }

    /// True when the line must not be broadcast: a chat command, or a plugin returned a bool.
    public static bool Chat(Caller c) =>
        Interface.CallHook("IOnPlayerChat", c.UserId, c.UserName, c.Line, (ConVar.Chat.ChatChannel)c.Channel, Players.Of(c)) is bool;
}

using System.Text.Json;

namespace RsfHost;

/// The server's console variables in `ConsoleSystem.Index.Server` (truth convars.json, as vanilla's index
/// holds every [ServerVar]): `String` reads the server's value and `Set` is the server's own set
/// (HostApi.convar, crates/rsf-server conn/convars.rs `get_or_set`). Running one from a console line stays
/// the server's (Commands.Console).
static class ServerConvars
{
    static readonly HashSet<ConsoleSystem.Command> owned = new(ReferenceEqualityComparer.Instance);

    public static bool Owns(ConsoleSystem.Command c) => owned.Contains(c);

    public static void Load(string path)
    {
        if (!File.Exists(path)) return;
        using var doc = JsonDocument.Parse(File.ReadAllBytes(path));
        foreach (var e in doc.RootElement.EnumerateArray())
        {
            if (!e.GetProperty("variable").GetBoolean()) continue;
            var full = e.GetProperty("fullName").GetString()!.ToLowerInvariant();
            var flags = e.GetProperty("flags").EnumerateArray().Select(f => f.GetString()).ToHashSet();
            var cmd = new ConsoleSystem.Command
            {
                Name = e.GetProperty("name").GetString(),
                Parent = e.GetProperty("parent").GetString(),
                FullName = full,
                Variable = true,
                ServerAdmin = flags.Contains("ServerAdmin"),
                ServerUser = flags.Contains("ServerUser"),
                RconOnly = flags.Contains("RconOnly"),
                Saved = flags.Contains("Saved"),
                Replicated = flags.Contains("Replicated"),
                ShowInAdminUI = flags.Contains("ShowInAdminUI"),
                Description = e.TryGetProperty("help", out var h) && h.ValueKind == JsonValueKind.String ? h.GetString() : string.Empty,
                DefaultValue = e.TryGetProperty("defaultValue", out var d) && d.ValueKind == JsonValueKind.String ? d.GetString() : "",
                GetOveride = () => Host.Convar(full, null) ?? "",
                SetOveride = v => Host.Convar(full, v),
            };
            owned.Add(cmd);
            ConsoleSystem.Index.Server.Dict[full] = cmd;
            if (cmd.Parent == "global") ConsoleSystem.Index.Server.GlobalDict[cmd.Name] = cmd;
        }
        ConsoleSystem.Index.All = ConsoleSystem.Index.Server.Dict.Values.ToArray();
    }
}

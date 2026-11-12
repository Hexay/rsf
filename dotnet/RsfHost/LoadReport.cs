using System.Reflection;
using System.Text.Json;
using Oxide.Core;
using Oxide.Core.Extensions;

namespace RsfHost;

/// What `modscan:load` reads per run: plugins and their state, loader errors, Oxide's error and
/// warning lines (hook failures name the stand-in member that threw), and every stand-in member hit.
static class LoadReport
{
    static readonly List<string> problems = new();

    public static void OnLog(string line)
    {
        if (line.Contains("[Error]") || line.Contains("[Warning]")) problems.Add(line);
    }

    public static string Json()
    {
        var plugins = Interface.Oxide.RootPluginManager.GetPlugins()
            .Where(p => !p.IsCorePlugin)
            .Select(p => new { name = p.Name, version = p.Version.ToString(), loaded = p.IsLoaded })
            .ToArray();
        var manager = typeof(OxideMod).GetField("extensionManager", BindingFlags.NonPublic | BindingFlags.Instance)
            ?.GetValue(Interface.Oxide) as ExtensionManager;
        var loaderErrors = new Dictionary<string, string>();
        foreach (var l in manager?.GetPluginLoaders() ?? [])
            foreach (var (k, v) in l.PluginErrors) loaderErrors[k] = v;
        return JsonSerializer.Serialize(new
        {
            plugins,
            loaderErrors,
            problems,
            hits = Rsf.Standin.NotImpl.Hits.Order().ToArray(),
        });
    }
}

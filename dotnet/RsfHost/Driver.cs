using System.Runtime.Loader;
using Oxide.Core;

namespace RsfHost;

/// Drives Oxide in place of Oxide.Unity and the patched game (research/plugins-oxide-recon.md § 3).
/// Sim thread only.
static class Driver
{
    static double now, started = double.NaN;
    static double lastFrame;

    public static void Boot(string root, string hostDir, string serverName, string[] hooks)
    {
        Environment.SetEnvironmentVariable("RSF_OXIDE_DIR", Path.GetFullPath(root));
        // Load from file into the default context first, so ExtensionManager reuses these and plugin
        // assemblies (loaded from bytes) bind to the same Oxide.Rust/Oxide.CSharp.
        foreach (var name in new[] { "Oxide.Common", "Oxide.Core", "Oxide.CSharp", "Oxide.Rust", "Assembly-CSharp" })
            AssemblyLoadContext.Default.LoadFromAssemblyPath(Path.Combine(hostDir, name + ".dll"));
        HookSync.Init(hooks);
        StartOxide();
        Host.Info($"Oxide {OxideMod.Version} on .NET {Environment.Version}: {Interface.Oxide.RootPluginManager.GetPlugins().Count()} plugins");
    }

    // Separate method: Oxide types must not be JIT-resolved before the assemblies above are loaded.
    static void StartOxide()
    {
        Interface.DebugCallback = msg => Host.Info(msg);
        Interface.Oxide.RegisterEngineClock(() => (float)(double.IsNaN(started) ? 0 : now - started));
        Interface.Initialize();
        HookSync.Refresh();
    }

    public static void Frame(double t)
    {
        if (double.IsNaN(started)) started = t;
        now = t;
        var dt = lastFrame == 0 ? 0f : (float)(t - lastFrame);
        lastFrame = t;
        Interface.Oxide.OnFrame(dt);
        HookSync.Refresh();
    }

    public static void ServerInitialized()
    {
        Interface.CallHook("IOnServerInitialized");
        HookSync.Refresh();
    }

    public static void ServerSave()
    {
        Interface.CallHook("OnServerSave");
    }

    public static void Shutdown()
    {
        Interface.CallHook("IOnServerShutdown");
        HookSync.Refresh();
    }

    public static bool Console(Caller c)
    {
        var handled = Commands.Console(c);
        HookSync.Refresh();
        return handled;
    }

    public static bool Chat(Caller c)
    {
        var handled = Commands.Chat(c);
        HookSync.Refresh();
        return handled;
    }
}

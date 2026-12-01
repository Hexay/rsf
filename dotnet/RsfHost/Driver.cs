using System.Reflection;
using System.Runtime.Loader;
using Oxide.Core;

namespace RsfHost;

/// Drives Oxide in place of Oxide.Unity and the patched game (research/plugins-oxide-recon.md § 3).
/// Sim thread only.
static class Driver
{
    static double now, started = double.NaN;
    static double lastFrame;
    // Without it the runtime's SIGINT default kills the process before the server's Ctrl+C shutdown runs.
    static System.Runtime.InteropServices.PosixSignalRegistration? sigint;

    public static void Boot(string root, string hostDir, Dictionary<string, string> info, string[] hooks)
    {
        sigint = System.Runtime.InteropServices.PosixSignalRegistration.Create(System.Runtime.InteropServices.PosixSignal.SIGINT, c => c.Cancel = true);
        Environment.SetEnvironmentVariable("RSF_OXIDE_DIR", Path.GetFullPath(root));
        // Load from file into the default context first, so ExtensionManager reuses these and plugin
        // assemblies (loaded from bytes) bind to the same Oxide.Rust/Oxide.CSharp.
        foreach (var name in new[] { "Oxide.Common", "Oxide.Core", "Oxide.CSharp", "Oxide.Rust", "Assembly-CSharp" })
            AssemblyLoadContext.Default.LoadFromAssemblyPath(Path.Combine(hostDir, name + ".dll"));
        HookSync.Init(hooks);
        OutboundGuard.Install();
        FirstChance.Install();
        ConfigureStandin(info);
        WorldSync.Boot();
        NetServer.Install(info);
        LoadHarmonyMods();
        StartOxide();
        Host.Info($"Oxide {OxideMod.Version} on .NET {Environment.Version}: {Interface.Oxide.RootPluginManager.GetPlugins().Count()} plugins");
    }

    // Separate methods: stand-in and Oxide types must not be JIT-resolved before the loads above.
    static void ConfigureStandin(Dictionary<string, string> info)
    {
        Rsf.Standin.Bridge.RunConsole = Host.RunConsole;
        Rsf.Standin.Bridge.Chat = Host.Chat;
        Rsf.Standin.Bridge.ClientCommand = Host.ClientCommand;
        Rsf.Standin.Bridge.Log = Host.Log;
        Rsf.Standin.Bridge.Original = Routing.Original;
        Rsf.Standin.RsfWorld.SyncContainer = ContainerSync.Sync;
        string? truth = null, world = null;
        foreach (var (key, value) in info)
        {
            if (key == "rsf.savefile") Rsf.Standin.Bridge.SaveFileName = value;
            else if (key == "rsf.build") Rsf.Standin.Bridge.BuildNumber = value;
            else if (key == "rsf.truth") truth = value;
            else if (key == "rsf.world") world = value;
            else if (key == "rsf.community") continue;
            else SetConvar(key, value);
        }
        if (truth != null) TruthData.Load(truth, world);
    }

    /// `server.hostname` → the stand-in's `ConVar.Server.hostname` (a data field).
    static void SetConvar(string key, string value)
    {
        var dot = key.IndexOf('.');
        if (dot <= 0) return;
        var typeName = "ConVar." + char.ToUpperInvariant(key[0]) + key[1..dot];
        var field = typeof(BasePlayer).Assembly.GetType(typeName)?.GetField(key[(dot + 1)..], BindingFlags.Public | BindingFlags.Static);
        if (field == null) { Host.Warn($"no stand-in convar {key}"); return; }
        try { field.SetValue(null, Convert.ChangeType(value, field.FieldType, System.Globalization.CultureInfo.InvariantCulture)); }
        catch (Exception e) { Host.Warn($"convar {key}={value}: {e.Message}"); }
    }

    /// Vanilla's `<server>/HarmonyMods/*.dll` (Bootstrap.StartupShared), before Oxide as in vanilla.
    static void LoadHarmonyMods() => HarmonyLoader.LoadHarmonyMods();

    static void StartOxide()
    {
        Interface.DebugCallback = msg =>
        {
            Host.Info(msg);
            Commands.OnLog(msg);
            LoadReport.OnLog(msg);
        };
        Interface.Oxide.RegisterEngineClock(() => (float)(double.IsNaN(started) ? 0 : now - started));
        Interface.Initialize();
        HookSync.Refresh();
        Routing.Refresh();
    }

    public static void Frame(double t)
    {
        if (double.IsNaN(started)) started = t;
        now = t;
        var dt = lastFrame == 0 ? 0f : (float)(t - lastFrame);
        lastFrame = t;
        Rsf.Standin.RsfClock.Now = t - started;
        Rsf.Standin.RsfClock.Delta = dt;
        Rsf.Standin.RsfClock.Frame++;
        WorldSync.BeforeFrame();
        Players.RefreshAll();
        SpawnSync.Refresh(t);
        Rsf.Standin.Behaviours.Tick((float)(t - started));
        Interface.Oxide.OnFrame(dt);
        WorldSync.AfterFrame();
        HookSync.Refresh();
        Routing.Refresh();
    }

    public static void ServerInitialized()
    {
        SpawnSync.Read();
        Interface.CallHook("IOnServerInitialized");
        HookSync.Refresh();
        Routing.Refresh();
    }

    public static void ServerSave() => Interface.CallHook("OnServerSave");

    public static void Shutdown()
    {
        Interface.CallHook("IOnServerShutdown");
        HookSync.Refresh();
    }
}

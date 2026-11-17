using System.Runtime.InteropServices;
using System.Runtime.Loader;

namespace RsfHost;

/// The exports rsf-plugins calls. Every one catches: an exception crossing into Rust aborts.
public static unsafe class Entry
{
    static string hostDir = "";

    [UnmanagedCallersOnly]
    public static int Init(HostApi* host, ManagedApi* managed)
    {
        if (host->AbiVersion != Host.AbiVersion) return -1;
        Host.Api = *host;
        managed->Boot = &Boot;
        managed->Frame = &Frame;
        managed->ServerInitialized = &ServerInitialized;
        managed->ServerSave = &ServerSave;
        managed->Shutdown = &Shutdown;
        managed->Console = &Console;
        managed->Chat = &Chat;
        managed->PlayerConnected = &PlayerConnected;
        managed->PlayerDisconnected = &PlayerDisconnected;
        managed->Report = &Report;
        managed->EntityHook = &EntityHook;
        managed->Routed = &Routed;
        managed->UserApprove = &UserApprove;
        return 0;
    }

    [UnmanagedCallersOnly]
    static int Routed(RouteAbi* call)
    {
        var called = false;
        var rc = Guard(() => called = Routing.Invoke(call));
        HookSync.Refresh();
        return rc < 0 ? rc : called ? 1 : 0;
    }

    [UnmanagedCallersOnly]
    static int EntityHook(uint hook, HookAbi* args)
    {
        var handled = false;
        var rc = Guard(() => handled = HookSync.Name(hook) is { } name && EntityHooks.Call(name, args));
        HookSync.Refresh();
        return rc < 0 ? rc : handled ? 1 : 0;
    }

    [UnmanagedCallersOnly]
    static int Boot(BootConfig* cfg)
    {
        hostDir = cfg->HostDir.ToString();
        AssemblyLoadContext.Default.Resolving += ResolveFromHostDir;
        var root = cfg->Root.ToString();
        var hooks = cfg->Hooks.ToString().Split('\n', StringSplitOptions.RemoveEmptyEntries);
        var info = cfg->Info.ToString().Split('\n', StringSplitOptions.RemoveEmptyEntries)
            .Select(l => l.Split('=', 2)).Where(kv => kv.Length == 2).ToDictionary(kv => kv[0], kv => kv[1]);
        info.TryAdd("server.hostname", cfg->ServerName.ToString());
        return Guard(() => Driver.Boot(root, hostDir, info, hooks));
    }

    [UnmanagedCallersOnly]
    static int Frame(double now) => Guard(() => Driver.Frame(now));

    [UnmanagedCallersOnly]
    static int ServerInitialized() => Guard(Driver.ServerInitialized);

    [UnmanagedCallersOnly]
    static int ServerSave() => Guard(Driver.ServerSave);

    [UnmanagedCallersOnly]
    static int Shutdown() => Guard(Driver.Shutdown);

    [UnmanagedCallersOnly]
    static int Console(CommandCall* call) => Answer(Caller.Of(call), Commands.Console);

    [UnmanagedCallersOnly]
    static int Chat(CommandCall* call) => Answer(Caller.Of(call), Commands.Chat);

    [UnmanagedCallersOnly]
    static int PlayerConnected(CommandCall* call) => Answer(Caller.Of(call), c => { Players.Connected(c); return true; });

    [UnmanagedCallersOnly]
    static int UserApprove(CommandCall* call) => Answer(Caller.Of(call), Players.Approve);

    [UnmanagedCallersOnly]
    static int PlayerDisconnected(CommandCall* call) => Answer(Caller.Of(call), c => { Players.Disconnected(c); return true; });

    [UnmanagedCallersOnly]
    static int Report() => Guard(() => Host.Reply(LoadReport.Json()));

    /// 1 = handled, 0 = not, < 0 = exception (logged).
    static int Answer(Caller c, Func<Caller, bool> f)
    {
        var handled = false;
        var rc = Guard(() => handled = f(c));
        HookSync.Refresh();
        return rc < 0 ? rc : handled ? 1 : 0;
    }

    static int Guard(Action a)
    {
        NetGroups.Epoch++;
        try
        {
            a();
            WriteBack.Flush();
            return 0;
        }
        catch (Exception e)
        {
            Host.Error(e.ToString());
            return -2;
        }
    }

    static System.Reflection.Assembly? ResolveFromHostDir(AssemblyLoadContext ctx, System.Reflection.AssemblyName name)
    {
        var path = Path.Combine(hostDir, name.Name + ".dll");
        return File.Exists(path) ? ctx.LoadFromAssemblyPath(path) : null;
    }
}

/// A console or chat line's origin, copied out of the native call.
public sealed record Caller(string Line, ulong UserId, string UserName, int AuthLevel, int Source, int Channel)
{
    public const int Server = 0, Rcon = 1, Client = 2;

    public static unsafe Caller Of(CommandCall* c) =>
        new(c->Line.ToString(), c->UserId, c->UserName.ToString(), c->AuthLevel, c->Source, c->Channel);
}

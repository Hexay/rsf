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
        return 0;
    }

    [UnmanagedCallersOnly]
    static int Boot(BootConfig* cfg)
    {
        hostDir = cfg->HostDir.ToString();
        AssemblyLoadContext.Default.Resolving += ResolveFromHostDir;
        var (root, name) = (cfg->Root.ToString(), cfg->ServerName.ToString());
        var hooks = cfg->Hooks.ToString().Split('\n', StringSplitOptions.RemoveEmptyEntries);
        return Guard(() => Driver.Boot(root, hostDir, name, hooks));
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
    static int Console(CommandCall* call)
    {
        var c = Caller.Of(call);
        var handled = false;
        var rc = Guard(() => handled = Driver.Console(c));
        return rc < 0 ? rc : handled ? 1 : 0;
    }

    [UnmanagedCallersOnly]
    static int Chat(CommandCall* call)
    {
        var c = Caller.Of(call);
        var handled = false;
        var rc = Guard(() => handled = Driver.Chat(c));
        return rc < 0 ? rc : handled ? 1 : 0;
    }

    static int Guard(Action a)
    {
        try
        {
            a();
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
public sealed record Caller(string Line, ulong UserId, string UserName, int AuthLevel, int Source)
{
    public const int Server = 0, Rcon = 1, Client = 2;

    public static unsafe Caller Of(CommandCall* c) =>
        new(c->Line.ToString(), c->UserId, c->UserName.ToString(), c->AuthLevel, c->Source);
}

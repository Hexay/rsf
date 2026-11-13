using System.Runtime.InteropServices;
using System.Text;

namespace RsfHost;

// Mirrors crates/rsf-plugins/src/abi.rs; bump AbiVersion together.
[StructLayout(LayoutKind.Sequential)]
public unsafe struct Str
{
    public byte* Ptr;
    public nuint Len;

    public override string ToString() => Ptr == null ? "" : Encoding.UTF8.GetString(Ptr, (int)Len);
}

[StructLayout(LayoutKind.Sequential)]
public unsafe struct HostApi
{
    public uint AbiVersion;
    public delegate* unmanaged<int, Str, void> Log;
    public delegate* unmanaged<Str, void> Reply;
    public delegate* unmanaged<Str, void> RunConsole;
    public delegate* unmanaged<ulong, Str, void> Chat;
    public delegate* unmanaged<Str, byte, void> HookSubscribed;
    public delegate* unmanaged<ulong, Str, void> ClientCommand;
}

[StructLayout(LayoutKind.Sequential)]
public struct BootConfig
{
    public Str Root;
    public Str HostDir;
    public Str ServerName;
    public Str Hooks;
    public Str Info;
}

[StructLayout(LayoutKind.Sequential)]
public struct CommandCall
{
    public Str Line;
    public ulong UserId;
    public Str UserName;
    public int AuthLevel;
    public int Source;
    public int Channel;
}

[StructLayout(LayoutKind.Sequential)]
public unsafe struct ManagedApi
{
    public delegate* unmanaged<BootConfig*, int> Boot;
    public delegate* unmanaged<double, int> Frame;
    public delegate* unmanaged<int> ServerInitialized;
    public delegate* unmanaged<int> ServerSave;
    public delegate* unmanaged<int> Shutdown;
    public delegate* unmanaged<CommandCall*, int> Console;
    public delegate* unmanaged<CommandCall*, int> Chat;
    public delegate* unmanaged<CommandCall*, int> PlayerConnected;
    public delegate* unmanaged<CommandCall*, int> PlayerDisconnected;
    public delegate* unmanaged<int> Report;
}

/// Calls into the Rust host. Sim thread only.
public static unsafe class Host
{
    public const uint AbiVersion = 2;
    internal static HostApi Api;

    public static void Log(int level, string msg) => Send(msg, s => Api.Log(level, s));
    public static void Info(string msg) => Log(1, msg);
    public static void Warn(string msg) => Log(2, msg);
    public static void Error(string msg) => Log(3, msg);
    public static void Reply(string msg) => Send(msg, s => Api.Reply(s));
    public static void RunConsole(string line) => Send(line, s => Api.RunConsole(s));
    public static void Chat(ulong userId, string msg) => Send(msg, s => Api.Chat(userId, s));
    public static void ClientCommand(ulong userId, string line) => Send(line, s => Api.ClientCommand(userId, s));
    public static void HookSubscribed(string hook, bool on) => Send(hook, s => Api.HookSubscribed(s, on ? (byte)1 : (byte)0));

    static void Send(string text, Action<Str> call)
    {
        if (Api.Log == null) return;
        var bytes = Encoding.UTF8.GetBytes(text ?? "");
        fixed (byte* p = bytes) call(new Str { Ptr = p, Len = (nuint)bytes.Length });
    }
}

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
    public delegate* unmanaged<EntityInfo*, nuint, nuint> Entities;
    public delegate* unmanaged<ulong, EntityInfo*, byte> Entity;
    public delegate* unmanaged<SkyTime*, byte> Sky;
    public delegate* unmanaged<SkyTime*, void> SetSky;
    public delegate* unmanaged<EntityWrite*, void> EntityWrite;
    public delegate* unmanaged<ItemGive*, void> GiveItem;
    public delegate* unmanaged<PacketAbi*, void> SendPacket;
    public delegate* unmanaged<ulong, ulong, void> SendSnapshot;
    public delegate* unmanaged<RouteAbi*, void> Original;
    public delegate* unmanaged<uint, ulong*, nuint, nuint> GroupSubscribers;
    public delegate* unmanaged<ulong, EntityInfo*, byte> Player;
    public delegate* unmanaged<ulong, float*, nuint, byte> Metabolism;
    public delegate* unmanaged<ulong, ItemInfo*, nuint, nuint> Inventory;
    public delegate* unmanaged<ulong, byte, ulong*, nuint, nuint> Team;
    public delegate* unmanaged<byte, float, float, double*, byte> Terrain;
    public delegate* unmanaged<Rsf.Standin.PhysicsQuery*, Rsf.Standin.PhysicsHit*, nuint, nuint> Physics;
    public delegate* unmanaged<float*, float, int, Rsf.Standin.NavHit*, byte> NavSample;
    public delegate* unmanaged<uint, float*, EntityInfo*, byte> Spawn;
    public delegate* unmanaged<ulong, int*, ItemInfo*, nuint, nuint> Container;
    public delegate* unmanaged<ulong, int, ItemInfo*, nuint, void> SetContainer;
}

/// Routing.cs says which slot holds what per site.
[StructLayout(LayoutKind.Sequential)]
public unsafe struct RouteAbi
{
    public Str Site;
    public ulong Ent, Other;
    public fixed float Vec[3];
    public fixed float Vec2[3];
    public fixed float F[2];
    public fixed long I[2];
    public Str S0, S1, S2;
    /// A non-void site's result (bool = 0/1), both ways.
    public double Ret;
}

[StructLayout(LayoutKind.Sequential)]
public unsafe struct PacketAbi
{
    public ulong* Users;
    public nuint UserCount;
    public byte* Data;
    public nuint Len;
    public byte Method, Priority, Channel;
}

[StructLayout(LayoutKind.Sequential)]
public struct HookItem
{
    public int ItemId;
    public int Amount;
    public ulong Skin;
}

[StructLayout(LayoutKind.Sequential)]
public unsafe struct HookAbi
{
    public EntityInfo* Ent;
    public EntityInfo* Other;
    public EntityInfo* Third;
    public HitAbi* Hit;
    public HookItem* Item;
    /// In: a hook's flag. Out: the plugin's bool result (0/1), else -1.
    public int Flag;
    public uint Prefab;
    public float Px, Py, Pz;
    public ulong Value;
    /// A team hook's team id; CanMoveItem's container id.
    public ulong Value2;
    public int I0, I1, I2;
    /// OnItemAction's action.
    public Str Text;
    /// OnPlayerVoice's data.
    public byte* Bytes;
    public nuint BytesLen;
}

[StructLayout(LayoutKind.Sequential)]
public struct EntityWrite
{
    /// Metabolism: NewFlags = PlayerSync attribute index, X = value.
    public const uint Position = 0, Flags = 1, Health = 2, Metabolism = 3;
    public ulong NetId;
    public uint Kind;
    public int NewFlags;
    public float X, Y, Z;
}

[StructLayout(LayoutKind.Sequential)]
public struct ItemGive
{
    public ulong UserId;
    public int ItemId;
    public int Amount;
    public ulong Skin;
    public int Reason;
}

[StructLayout(LayoutKind.Sequential)]
public struct EntityInfo
{
    public ulong NetId;
    public uint PrefabId;
    public int Flags;
    public ulong OwnerId;
    public ulong UserId;
    public float Px, Py, Pz;
    public float Rx, Ry, Rz;
    public float Health;
    public ulong Parent;
    public const uint NoGroup = uint.MaxValue;
    public uint Group;
}

[StructLayout(LayoutKind.Sequential)]
public struct SkyTime
{
    public float Hour;
    public int Day, Month, Year;
    public float Sunrise, Sunset;
}

[StructLayout(LayoutKind.Sequential)]
public unsafe struct HitAbi
{
    public float* Damage;
    public uint DamageLen;
    public float Hx, Hy, Hz;
    public uint HitBone;
    public uint WeaponPrefab;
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
    public delegate* unmanaged<uint, HookAbi*, int> EntityHook;
    public delegate* unmanaged<RouteAbi*, int> Routed;
}

/// Calls into the Rust host. Sim thread only.
public static unsafe partial class Host
{
    public const uint AbiVersion = 13;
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

    public static EntityInfo[] Entities() =>
        Api.Entities == null ? [] : Fill<EntityInfo>(256, (p, cap) => Api.Entities(p, cap));

    public static ulong[] GroupSubscribers(uint group) =>
        Api.GroupSubscribers == null ? [] : Fill<ulong>(16, (p, cap) => Api.GroupSubscribers(group, p, cap));

    /// `[id, leader, members…]` of a team by id, or of a player's (`byUser`); empty for none.
    public static ulong[] Team(ulong key, bool byUser) =>
        Api.Team == null ? [] : Fill<ulong>(16, (p, cap) => Api.Team(key, byUser ? (byte)1 : (byte)0, p, cap));

    internal delegate nuint Lister<T>(T* buf, nuint cap) where T : unmanaged;

    /// A list callback: called again with a bigger buffer when the first was short.
    internal static T[] Fill<T>(int size, Lister<T> list) where T : unmanaged
    {
        var buf = new T[size];
        while (true)
        {
            nuint n;
            fixed (T* p = buf) n = list(p, (nuint)buf.Length);
            if ((int)n <= buf.Length) return buf[..(int)n];
            buf = new T[(int)n];
        }
    }

    public static EntityInfo? Entity(ulong netId)
    {
        EntityInfo e;
        return Api.Entity != null && Api.Entity(netId, &e) == 1 ? e : null;
    }

    public static EntityInfo? Player(ulong userId)
    {
        EntityInfo e;
        return Api.Player != null && Api.Player(userId, &e) == 1 ? e : null;
    }

    public static SkyTime? Sky()
    {
        SkyTime t;
        return Api.Sky != null && Api.Sky(&t) == 1 ? t : null;
    }

    public static void SetSky(SkyTime t)
    {
        if (Api.SetSky != null) Api.SetSky(&t);
    }

    /// `kind` as rsf_plugins::Terrain; null without a map.
    public static double? Terrain(byte kind, float x, float z)
    {
        double v;
        return Api.Terrain != null && Api.Terrain(kind, x, z, &v) == 1 ? v : null;
    }

    public static void Write(EntityWrite w)
    {
        if (Api.EntityWrite != null) Api.EntityWrite(&w);
    }

    public static void GiveItem(ItemGive g)
    {
        if (Api.GiveItem != null) Api.GiveItem(&g);
    }

    public static void SendPacket(ReadOnlySpan<ulong> users, ReadOnlySpan<byte> data, byte method, byte priority, byte channel)
    {
        if (Api.SendPacket == null) return;
        fixed (ulong* u = users)
        fixed (byte* d = data)
        {
            var p = new PacketAbi { Users = u, UserCount = (nuint)users.Length, Data = d, Len = (nuint)data.Length, Method = method, Priority = priority, Channel = channel };
            Api.SendPacket(&p);
        }
    }

    public static void SendSnapshot(ulong userId, ulong netId)
    {
        if (Api.SendSnapshot != null) Api.SendSnapshot(userId, netId);
    }

    static void Send(string text, Action<Str> call)
    {
        if (Api.Log == null) return;
        var bytes = Encoding.UTF8.GetBytes(text ?? "");
        fixed (byte* p = bytes) call(new Str { Ptr = p, Len = (nuint)bytes.Length });
    }
}

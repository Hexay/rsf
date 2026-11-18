using System.Runtime.InteropServices;

namespace RsfHost;

/// crates/rsf-plugins/src/abi.rs's HostApi, field for field (Native.cs has the rest of the ABI).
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
    public delegate* unmanaged<byte*, nuint, nuint> SpawnPopulations;
    public delegate* unmanaged<Str, void> SpawnCommand;
    public delegate* unmanaged<ulong, float> WaterFactor;
    public delegate* unmanaged<byte*, nuint, nuint> WorldPrefabs;
    public delegate* unmanaged<ulong, int*, byte> Magazine;
    public delegate* unmanaged<Str, Str, byte, byte*, nuint, nint> Convar;
    public delegate* unmanaged<ulong, CraftInfo*, nuint, nuint> CraftQueue;
    public delegate* unmanaged<WeatherInfo*, byte> Weather;
    public delegate* unmanaged<ulong, int*, byte> Livestock;
}

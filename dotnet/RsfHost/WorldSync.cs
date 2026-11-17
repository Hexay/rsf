using System.Reflection;
using Rsf.Standin;

namespace RsfHost;

/// Wires the stand-in's world reads (Rsf.Standin.World) to the server: live entity proxies, the sky clock
/// (TOD_Sky.Cycle in before each frame, plugin changes out after it) and SingletonComponent instances.
static class WorldSync
{
    static TOD_CycleParameters? cycle;
    static (float Hour, int Day, int Month, int Year) last;

    public static void Boot()
    {
        RsfWorld.Live = () => Entities.All();
        RsfWorld.SyncEntities = Entities.SyncRealm;
        RsfWorld.FindEntity = id => Entities.Find(id);
        RsfWorld.CreateEntity = Entities.Create;
        RsfWorld.Spawn = Entities.Spawn;
        RsfWorld.Sky = Sky();
        RsfWorld.Give = (user, item, amount, skin, reason) =>
            Host.GiveItem(new ItemGive { UserId = user, ItemId = item, Amount = amount, Skin = skin, Reason = reason });
        RsfWorld.Team = Host.Team;
        RsfWorld.Terrain = Host.Terrain;
        RsfPhysics.Query = Host.Physics;
        RsfPhysics.NavSample = Host.NavSample;
        RsfPhysics.Entity = id => Entities.Find(id);
        TerrainMaps();
        Singletons();
        ClimateParts();
        SpawnSync.Boot();
        RsfWorld.PlayerName = Players.Name;
        RsfWorld.WaterFactor = Host.WaterFactor;
        if (SingletonComponent<ServerMgr>.Instance is { } mgr) mgr.persistance = (UserPersistance)Proxy.Create(typeof(UserPersistance));
        // TODO: skins.asset from truth; empty keeps ForItem's callers (WeaponDamageScaler) off FileSystem.Load.
        var skins = (ItemSkinDirectory)Proxy.Create(typeof(ItemSkinDirectory));
        skins.skins = Array.Empty<ItemSkinDirectory.Skin>();
        ItemSkinDirectory._Instance = skins;
    }

    /// TerrainMeta's height/water/topology maps (their samplers read the server: Standin/Impl/Terrain.cs)
    /// and its extent, from `server.worldsize`.
    static void TerrainMaps()
    {
        TerrainMeta.HeightMap = (TerrainHeightMap)Proxy.Create(typeof(TerrainHeightMap));
        TerrainMeta.WaterMap = (TerrainWaterMap)Proxy.Create(typeof(TerrainWaterMap));
        TerrainMeta.TopologyMap = (TerrainTopologyMap)Proxy.Create(typeof(TerrainTopologyMap));
        RsfWorld.Created.AddRange(new UnityEngine.Object[] { TerrainMeta.HeightMap, TerrainMeta.WaterMap, TerrainMeta.TopologyMap });
        float size = ConVar.Server.worldsize;
        // TerrainGenerator: 1000 m tall, its origin 500 m down (crates/rsf-server/src/world/height.rs).
        TerrainMeta.Size = new UnityEngine.Vector3(size, 1000f, size);
        TerrainMeta.Position = new UnityEngine.Vector3(-size / 2, -500f, -size / 2);
        // Connected players only (Players.cs); the entity and brain grids stay empty.
        BaseEntity.Query.Server = new BaseEntity.Query.EntityTree(size > 0 ? size : Spatial.Grid<BaseEntity>.DefaultWorldSize);
        World.Serialization = MapPrefabs();
    }

    /// The map's prefab records only: maps and paths stay empty.
    static WorldSerialization MapPrefabs()
    {
        var ws = new WorldSerialization();
        ws.world.prefabs ??= new List<ProtoBuf.PrefabData>();
        using var r = new BinaryReader(new MemoryStream(Host.WorldPrefabs()));
        ProtoBuf.VectorData V() => new(r.ReadSingle(), r.ReadSingle(), r.ReadSingle());
        while (r.BaseStream.Position < r.BaseStream.Length)
        {
            var p = new ProtoBuf.PrefabData { id = r.ReadUInt32(), position = V(), rotation = V(), scale = V() };
            p.category = System.Text.Encoding.UTF8.GetString(r.ReadBytes(r.ReadUInt16()));
            ws.world.prefabs.Add(p);
        }
        return ws;
    }

    static TOD_Sky Sky()
    {
        var sky = (TOD_Sky)Proxy.Create(typeof(TOD_Sky));
        cycle = sky.Cycle ??= new TOD_CycleParameters();
        sky.World = TruthData.SkyWorld;
        var components = (TOD_Components)Proxy.Create(typeof(TOD_Components));
        var time = (TOD_Time)Proxy.Create(typeof(TOD_Time));
        Set(components, "Time", time);
        Set(sky, "Components", components);
        // FindObjectOfType<TOD_Time>() (AlwaysDay) finds the scene's sky objects.
        RsfWorld.Created.AddRange(new UnityEngine.Object[] { sky, components, time });
        // Until the first frame: the server's are set by BeforeFrame.
        Set(sky, "SunriseTime", 7f);
        Set(sky, "SunsetTime", 19f);
        return sky;
    }

    public static void BeforeFrame()
    {
        if (cycle == null || RsfWorld.Sky == null || Host.Sky() is not { } t) return;
        (cycle.Hour, cycle.Day, cycle.Month, cycle.Year) = (t.Hour, t.Day, t.Month, t.Year);
        last = (t.Hour, t.Day, t.Month, t.Year);
        Set(RsfWorld.Sky, "SunriseTime", t.Sunrise);
        Set(RsfWorld.Sky, "SunsetTime", t.Sunset);
        var day = t.Hour >= RsfWorld.Sky.SunriseTime && t.Hour < RsfWorld.Sky.SunsetTime;
        Set(RsfWorld.Sky, "IsDay", day);
        Set(RsfWorld.Sky, "IsNight", !day);
    }

    public static void AfterFrame()
    {
        if (cycle == null || (cycle.Hour, cycle.Day, cycle.Month, cycle.Year) == last) return;
        last = (cycle.Hour, cycle.Day, cycle.Month, cycle.Year);
        Host.SetSky(new SkyTime { Hour = cycle.Hour, Day = cycle.Day, Month = cycle.Month, Year = cycle.Year });
    }

    /// `SingletonComponent<T>.Instance` for every concrete T: an unpopulated proxy, so lookups through it
    /// reach its (throwing or vanilla) members instead of a null reference.
    static void Singletons()
    {
        foreach (var t in typeof(BaseEntity).Assembly.GetTypes())
        {
            if (t.IsAbstract || t.IsGenericTypeDefinition) continue;
            // Server-side singleton entities (RelationshipManager.ServerInstance…).
            if (t.GetProperty("ServerInstance", BindingFlags.Public | BindingFlags.Static) is { CanWrite: true } si && si.PropertyType == t && si.GetValue(null) == null)
                try { si.SetValue(null, Proxy.Create(t)); } catch (Exception e) { Host.Warn($"server instance {t.Name}: {e.InnerException?.Message ?? e.Message}"); }
            else if (t.GetField("ServerInstance", BindingFlags.Public | BindingFlags.Static) is { } sf && sf.FieldType == t && sf.GetValue(null) == null)
                try { sf.SetValue(null, Proxy.Create(t)); } catch (Exception e) { Host.Warn($"server instance {t.Name}: {e.InnerException?.Message ?? e.Message}"); }
            for (var b = t.BaseType; b != null; b = b.BaseType)
            {
                if (!b.IsGenericType || b.GetGenericTypeDefinition() != typeof(SingletonComponent<>) || b.GetGenericArguments()[0] != t) continue;
                if (b.GetField("Instance", BindingFlags.Public | BindingFlags.Static) is { } f && f.GetValue(null) == null)
                    try { f.SetValue(null, Proxy.Create(t)); } catch (Exception e) { Host.Warn($"singleton {t.Name}: {e.InnerException?.Message ?? e.Message}"); }
                break;
            }
        }
    }

    /// port: Climate.Awake (presets Reset, overrides at -1), plus the prefab's Weather chances from truth.
    // TODO: WeatherState stays Reset; mirror the server's (rsf_io::climate) through the host API.
    static void ClimateParts()
    {
        if (SingletonComponent<Climate>.Instance is not { } c) return;
        static WeatherPreset Preset()
        {
            var p = (WeatherPreset)Proxy.Create(typeof(WeatherPreset));
            p.Reset();
            return p;
        }
        c.WeatherState = Preset();
        c.DeepSeaWeatherState = Preset();
        c.WeatherClampsMin = Preset();
        c.WeatherClampsMax = Preset();
        c.WeatherOverrides = Preset();
        c.Overrides = new LegacyWeatherState(c.WeatherOverrides);
        c.Weather = TruthData.Weather;
    }

    static void Set(object target, string member, object? value)
    {
        const BindingFlags inst = BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic;
        var t = target.GetType();
        if (t.GetField(member, inst) is { } f) f.SetValue(target, value);
        else t.GetProperty(member, inst)?.SetValue(target, value);
    }
}

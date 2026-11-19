using System.Text.Json;
using Rsf.Standin;

namespace RsfHost;

/// Entity proxies by net id: one stand-in object of the entity's vanilla type (truth entities.json), refreshed
/// from the server's snapshot (Host.Entity/Entities) whenever a plugin can see it. Players are Players' proxies.
static class Entities
{
    static readonly Dictionary<ulong, BaseNetworkable> byId = new();
    static readonly Dictionary<uint, (string Path, Type? Type)> prefabs = new();

    public static IReadOnlyDictionary<uint, (string Path, Type? Type)> Prefabs => prefabs;

    /// prefabID → (path, stand-in type) from entities.json: the type, else the nearest concrete one
    /// of its `typeChain` the stand-in has.
    public static void LoadPrefabs(string path)
    {
        if (!File.Exists(path)) return;
        var named = EntityTypes();
        using var doc = JsonDocument.Parse(File.ReadAllBytes(path));
        foreach (var e in doc.RootElement.EnumerateArray())
        {
            var p = e.GetProperty("path").GetString() ?? "";
            var chain = e.TryGetProperty("typeChain", out var c) ? c.EnumerateArray().Select(x => x.GetString() ?? "") : [];
            var t = chain.Prepend(e.GetProperty("type").GetString() ?? "").Select(n => named.GetValueOrDefault(n)).FirstOrDefault(x => x is { IsAbstract: false });
            prefabs[e.GetProperty("prefabID").GetUInt32()] = (p.ToLowerInvariant(), t);
        }
    }

    /// Stand-in entity types by simple name (truth names them without namespace, e.g. Rust.Ai.Gen2.Cow
    /// as "Cow"); a name two namespaces share maps to neither.
    static Dictionary<string, Type?> EntityTypes()
    {
        Type?[] all;
        try { all = typeof(BaseNetworkable).Assembly.GetTypes(); }
        catch (System.Reflection.ReflectionTypeLoadException ex) { all = ex.Types; }
        return all.OfType<Type>().Where(t => typeof(BaseNetworkable).IsAssignableFrom(t))
            .GroupBy(t => t.Name).ToDictionary(g => g.Key, g => g.Count() == 1 ? g.First() : null);
    }

    public static BaseNetworkable? Of(in EntityInfo e)
    {
        if (e.UserId != 0) return Refresh(Players.OfId(e.UserId), e);
        if (!byId.TryGetValue(e.NetId, out var p) || p.rsfDestroyed)
        {
            var known = prefabs.TryGetValue(e.PrefabId, out var pf);
            var type = known && pf.Type is { IsAbstract: false } t ? t : typeof(BaseEntity);
            p = (BaseNetworkable)Proxy.Create(type);
            if (known)
            {
                RsfHost.Prefabs.Fill(p, pf.Path);
                // GameManager.CreatePrefab names the instance by its prefab path (LootFill.name reads it).
                p.name = pf.Path;
            }
            byId[e.NetId] = p;
        }
        return Refresh(p, e);
    }

    public static BaseNetworkable? Find(ulong netId) => Host.Entity(netId) is { } e ? Of(e) : null;

    /// User `userId`'s proxy as entity `netId`, which may carry no user id yet (PlayerInit sets it).
    public static BasePlayer? Player(ulong netId, ulong userId) =>
        Host.Entity(netId) is { } e ? (BasePlayer)Refresh(Players.OfId(userId), e) : null;

    /// `GameManager.CreateEntity`: an unspawned proxy of the prefab's vanilla type at the pose.
    public static BaseEntity? Create(string path, UnityEngine.Vector3 pos, UnityEngine.Quaternion rot)
    {
        var id = prefabs.FirstOrDefault(kv => kv.Value.Path == path).Key;
        if (id == 0 || prefabs[id].Type is not { IsAbstract: false } t || !typeof(BaseEntity).IsAssignableFrom(t)) return null;
        var p = (BaseEntity)Proxy.Create(t);
        p.prefabID = id;
        p._prefabName = path;
        p.name = path;
        p.transform.position = pos;
        p.transform.rotation = rot;
        return p;
    }

    /// `Spawn`: the server spawns it now and this proxy becomes that entity's.
    public static bool Spawn(BaseNetworkable p)
    {
        if (Host.Spawn(p.prefabID, p.transform.position, p.transform.eulerAngles) is not { } e) return false;
        byId[e.NetId] = p;
        Refresh(p, e);
        return true;
    }

    static int realmEpoch = -1;

    /// `serverEntities`' list (Standin/Impl/EntityRealm.cs): every live proxy, refilled once per managed call.
    public static void SyncRealm(ListDictionary<NetworkableId, BaseNetworkable> list)
    {
        if (realmEpoch == NetGroups.Epoch) return;
        realmEpoch = NetGroups.Epoch;
        list.Clear();
        foreach (var p in All())
            if (!list.Contains(p.net.ID)) list.Add(p.net.ID, p);
    }

    /// Every entity the server has now; proxies of entities that are gone are destroyed.
    public static List<BaseNetworkable> All()
    {
        var live = Host.Entities();
        var seen = new HashSet<ulong>();
        var list = new List<BaseNetworkable>(live.Length);
        foreach (var e in live)
        {
            seen.Add(e.NetId);
            if (Of(e) is { } p) list.Add(p);
        }
        foreach (var id in byId.Keys.Where(id => !seen.Contains(id)).ToList()) Destroyed(id);
        return list;
    }

    public static void Destroyed(ulong netId)
    {
        if (!byId.Remove(netId, out var p)) return;
        WriteBack.Forget(p);
        p.rsfDestroyed = true;
        p.IsDestroyed = true;
        p.isSpawned = false;
    }

    static BaseNetworkable Refresh(BaseNetworkable p, in EntityInfo e)
    {
        p.net ??= new Network.Networkable();
        p.net.ID = new NetworkableId(e.NetId);
        p.net.group = NetGroups.Of(e.Group);
        p.prefabID = e.PrefabId;
        if (prefabs.TryGetValue(e.PrefabId, out var pf)) p._prefabName = pf.Path;
        p.isSpawned = true;
        p.transform.position = new UnityEngine.Vector3(e.Px, e.Py, e.Pz);
        p.transform.eulerAngles = new UnityEngine.Vector3(e.Rx, e.Ry, e.Rz);
        // A player's EntityInfo.Flags are its PlayerFlags (rsf-server plugins/view.rs).
        if (p is BasePlayer bp)
        {
            bp.playerFlags = (BasePlayer.PlayerFlags)e.Flags;
            // A player-type NPC: vanilla's userID is a random id (NPCPlayer.ServerInit), not on the ABI; plugins key permissions on it.
            if (bp.UserIDString == null) (bp.userID, bp.UserIDString) = (e.NetId, e.NetId.ToString());
            if (bp.eyes != null && (e.Ex, e.Ey, e.Ez, e.Ew) != (0, 0, 0, 0)) bp.eyes.bodyRotation = new UnityEngine.Quaternion(e.Ex, e.Ey, e.Ez, e.Ew);
            PlayerSync.Refresh(bp, e.NetId);
        }
        if (p is BaseProjectile gun && Host.Magazine(e.NetId) is { } m)
        {
            var mag = gun.primaryMagazine ??= new BaseProjectile.Magazine();
            (mag.capacity, mag.contents) = (m.Capacity, m.Contents);
            if (mag.ammoType?.itemid != m.AmmoType) mag.ammoType = m.AmmoType == 0 ? null : ItemManager.FindItemDefinition(m.AmmoType);
        }
        // GeneScale, Expressed and a plugin's species key read these.
        if (p is Rust.Ai.Gen2.LivestockAnimal herd && Host.Livestock(e.NetId) is { } l) (herd.Genes, herd.IsMale) = (l.Genes, l.IsMale);
        if (p is BaseEntity be)
        {
            if (p is not BasePlayer) be.flags = (BaseEntity.Flags)e.Flags;
            be.OwnerID = e.OwnerId;
            be.parentEntity.uid = new NetworkableId(e.Parent);
        }
        if (p is BaseCombatEntity c) c._health = e.Health;
        // Its inventory is a field (IndustrialCrafter's interface getter reads the field): read where the proxy is seen.
        if (p is DroppedItemContainer or LootableCorpse or IndustrialCrafter) ContainerSync.Sync((BaseEntity)p);
        WriteBack.Seen(p, e);
        return p;
    }
}

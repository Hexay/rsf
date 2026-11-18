using Rsf.Standin;

namespace RsfHost;

/// `HostApi.physics` / `nav_sample` (crates/rsf-plugins/src/queries.rs) behind Standin's RsfPhysics.
public static unsafe partial class Host
{
    public static PhysicsHit[] Physics(PhysicsQuery q) =>
        Api.Physics == null ? [] : Fill<PhysicsHit>(8, (p, cap) =>
        {
            var local = q;
            return Api.Physics(&local, p, cap);
        });

    public static EntityInfo? Spawn(uint prefabId, UnityEngine.Vector3 pos, UnityEngine.Vector3 euler)
    {
        if (Api.Spawn == null) return null;
        var pose = stackalloc float[] { pos.x, pos.y, pos.z, euler.x, euler.y, euler.z };
        EntityInfo e;
        return Api.Spawn(prefabId, pose, &e) == 1 ? e : null;
    }

    /// `HostApi.spawn_populations`: populate/plugin.rs's JSON ("" without a spawner).
    public static string SpawnPopulations() =>
        Api.SpawnPopulations == null ? "" : System.Text.Encoding.UTF8.GetString(Fill<byte>(8192, (p, cap) => Api.SpawnPopulations(p, cap)));

    /// `HostApi.world_prefabs`: the map's prefab records, packed (crates/rsf-plugins/src/world.rs).
    public static byte[] WorldPrefabs() =>
        Api.WorldPrefabs == null ? [] : Fill<byte>(1 << 20, (p, cap) => Api.WorldPrefabs(p, cap));

    public static void SpawnCommand(string cmd)
    {
        if (Api.SpawnCommand != null) Send(cmd, s => Api.SpawnCommand(s));
    }

    public static float WaterFactor(ulong netId) => Api.WaterFactor == null ? 0f : Api.WaterFactor(netId);

    /// A gun's (capacity, contents, ammo item id); null for anything else.
    public static (int Capacity, int Contents, int AmmoType)? Magazine(ulong netId)
    {
        if (Api.Magazine == null) return null;
        var m = stackalloc int[3];
        return Api.Magazine(netId, m) == 1 ? (m[0], m[1], m[2]) : null;
    }

    /// A livestock animal's (Genes, IsMale); null for anything else.
    public static (int Genes, bool IsMale)? Livestock(ulong netId)
    {
        if (Api.Livestock == null) return null;
        var l = stackalloc int[2];
        return Api.Livestock(netId, l) == 1 ? (l[0], l[1] != 0) : null;
    }

    /// A server convar's value, after setting it to `set` when given; null for an unknown name.
    public static string? Convar(string name, string? set)
    {
        if (Api.Convar == null) return null;
        byte[] n = System.Text.Encoding.UTF8.GetBytes(name), v = System.Text.Encoding.UTF8.GetBytes(set ?? "");
        var buf = new byte[256];
        var doSet = set != null;
        while (true)
        {
            nint len;
            fixed (byte* pn = n, pv = v, pb = buf)
                len = Api.Convar(new Str { Ptr = pn, Len = (nuint)n.Length }, new Str { Ptr = pv, Len = (nuint)v.Length }, doSet ? (byte)1 : (byte)0, pb, (nuint)buf.Length);
            if (len < 0) return null;
            if (len <= buf.Length) return System.Text.Encoding.UTF8.GetString(buf, 0, (int)len);
            (buf, doSet) = (new byte[len], false);
        }
    }

    public static NavHit? NavSample(UnityEngine.Vector3 pos, float maxDistance, int areaMask)
    {
        if (Api.NavSample == null) return null;
        var p = stackalloc float[] { pos.x, pos.y, pos.z };
        NavHit h;
        return Api.NavSample(p, maxDistance, areaMask, &h) == 1 ? h : null;
    }
}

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

    public static NavHit? NavSample(UnityEngine.Vector3 pos, float maxDistance, int areaMask)
    {
        if (Api.NavSample == null) return null;
        var p = stackalloc float[] { pos.x, pos.y, pos.z };
        NavHit h;
        return Api.NavSample(p, maxDistance, areaMask, &h) == 1 ? h : null;
    }
}

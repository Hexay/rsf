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

    public static NavHit? NavSample(UnityEngine.Vector3 pos, float maxDistance, int areaMask)
    {
        if (Api.NavSample == null) return null;
        var p = stackalloc float[] { pos.x, pos.y, pos.z };
        NavHit h;
        return Api.NavSample(p, maxDistance, areaMask, &h) == 1 ? h : null;
    }
}

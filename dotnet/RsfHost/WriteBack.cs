using Rsf.Standin;

namespace RsfHost;

/// Plugin writes to entity proxies: each proxy keeps the server's last values (set by Entities.Refresh), and
/// after every managed call a changed position, flags or health goes to the server as an EntityWrite.
static class WriteBack
{
    /// Ammo: a gun's primaryMagazine.contents (-1 = none).
    record struct Snap(ulong NetId, UnityEngine.Vector3 Position, int Flags, float Health, int Ammo);

    static readonly Dictionary<BaseNetworkable, Snap> seen = new(ReferenceEqualityComparer.Instance);

    /// After Refresh set the server's pose: read back, since a plugin-parented proxy stores it parent-local
    /// (rounding would read as a move).
    public static void Seen(BaseNetworkable p, in EntityInfo e) =>
        seen[p] = new Snap(e.NetId, p.transform.position, e.Flags, e.Health, Ammo(p));

    static int Ammo(BaseNetworkable p) => (p as BaseProjectile)?.primaryMagazine?.contents ?? -1;

    public static void Forget(BaseNetworkable p) => seen.Remove(p);

    public static void Flush()
    {
        foreach (var (p, s) in seen.ToList())
        {
            if (p.rsfDestroyed) { seen.Remove(p); continue; }
            var now = Current(p, s);
            if (now == s) continue;
            seen[p] = now;
            if (now.Position != s.Position)
                Host.Write(new EntityWrite { NetId = s.NetId, Kind = EntityWrite.Position, X = now.Position.x, Y = now.Position.y, Z = now.Position.z });
            if (now.Flags != s.Flags) Host.Write(new EntityWrite { NetId = s.NetId, Kind = EntityWrite.Flags, NewFlags = now.Flags });
            if (now.Health != s.Health) Host.Write(new EntityWrite { NetId = s.NetId, Kind = EntityWrite.Health, X = now.Health });
            if (now.Ammo != s.Ammo && now.Ammo >= 0) Host.Write(new EntityWrite { NetId = s.NetId, Kind = EntityWrite.Magazine, NewFlags = now.Ammo });
        }
        PlayerSync.Flush();
        ContainerSync.Flush();
        SpawnSync.Flush();
    }

    static Snap Current(BaseNetworkable p, Snap s) => s with
    {
        Position = p.transform.position,
        Flags = p switch { BasePlayer bp => (int)bp.playerFlags, BaseEntity be => (int)be.flags, _ => s.Flags },
        Health = p is BaseCombatEntity c ? c._health : s.Health,
        Ammo = Ammo(p),
    };
}

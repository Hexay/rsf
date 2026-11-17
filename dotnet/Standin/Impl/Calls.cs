using System.Runtime.CompilerServices;
using Rsf.Standin;
using Rust;
using UnityEngine;

// Methods whose effect is the server's (Sites keys; crates/rsf-server/src/plugins/route.rs runs the port after
// the managed call). NoInlining keeps Harmony patches on them.

public partial class BaseEntity
{
    public void SetParent(BaseEntity entity, bool worldPositionStays = false, bool sendImmediate = false) =>
        SetParent(entity, 0u, worldPositionStays, sendImmediate);

    public void SetParent(BaseEntity entity, string strBone, bool worldPositionStays = false, bool sendImmediate = false) =>
        SetParent(entity, !string.IsNullOrEmpty(strBone) ? StringPool.Get(strBone) : 0u, worldPositionStays, sendImmediate);

    /// The proxy is parented at once (bones are the parent's own transform); a spawned entity's server parent
    /// follows after the call, an unspawned one's at its Spawn (Spawn.cs).
    [MethodImpl(MethodImplOptions.NoInlining)]
    public void SetParent(BaseEntity entity, uint boneID, bool worldPositionStays = false, bool sendImmediate = false)
    {
        if (entity != null && (entity == this || entity.transform.IsChildOf(transform))) return;
        parentEntity.Set(entity);
        parentBone = entity == null ? 0u : boneID;
        transform.SetParent(entity?.transform, worldPositionStays);
        Bridge.Original(Sites.SetParent, this, new object[] { entity, boneID, worldPositionStays, sendImmediate });
    }
}

public partial class BaseCombatEntity
{
    public void Hurt(float amount) => Hurt(Mathf.Abs(amount), DamageType.Generic);

    [MethodImpl(MethodImplOptions.NoInlining)]
    public void Hurt(float amount, DamageType type, BaseEntity attacker = null, bool useProtection = true) =>
        Bridge.Original(Sites.Hurt, this, new object[] { amount, type, attacker, useProtection });
}

public partial class BasePlayer
{
    [MethodImpl(MethodImplOptions.NoInlining)]
    public void EndLooting() => Bridge.Original(Sites.EndLooting, this, new object[0]);

    [MethodImpl(MethodImplOptions.NoInlining)]
    public void EnsureDismounted() => Bridge.Original(Sites.EnsureDismounted, this, new object[0]);

    // The HitInfo is not passed on: the server's death has no initiator then (lastAttacker's).
    [MethodImpl(MethodImplOptions.NoInlining)]
    public override void Die(HitInfo info = null) => Bridge.Original(Sites.Die, this, new object[] { info });
}

public partial class BaseMountable
{
    [MethodImpl(MethodImplOptions.NoInlining)]
    public void DismountPlayer(BasePlayer player, bool lite = false) => Bridge.Original(Sites.DismountPlayer, this, new object[] { player, lite });
}

public partial class BaseOven
{
    [MethodImpl(MethodImplOptions.NoInlining)]
    public virtual void StartCooking() => Bridge.Original(Sites.StartCooking, this, new object[0]);

    [MethodImpl(MethodImplOptions.NoInlining)]
    public virtual void StopCooking() => Bridge.Original(Sites.StopCooking, this, new object[0]);
}

// At once (RsfHost resyncs `inventory`); OnLootSpawn does not fire for a plugin's own SpawnLoot.
public partial class LootContainer
{
    [MethodImpl(MethodImplOptions.NoInlining)]
    public virtual void SpawnLoot() => Bridge.Original(Sites.SpawnLoot, this, new object[0]);

    [MethodImpl(MethodImplOptions.NoInlining)]
    public virtual void PopulateLoot() => Bridge.Original(Sites.PopulateLoot, this, new object[0]);
}

public partial class PlayerLoot
{
    [MethodImpl(MethodImplOptions.NoInlining)]
    public void Clear() => Bridge.Original(Sites.LootClear, baseEntity, new object[0]);
}

public partial class HeldEntity
{
    /// The owner's item whose held entity this is (PlayerSync sets each item's `heldEntity`).
    public Item GetItem()
    {
        if (net == null || GetOwnerPlayer()?.inventory is not { } inv) return null;
        foreach (var c in new[] { inv.containerBelt, inv.containerMain, inv.containerWear })
            if (c?.itemList != null)
                foreach (var i in c.itemList)
                    if (i.heldEntity.uid == net.ID) return i;
        return null;
    }
}

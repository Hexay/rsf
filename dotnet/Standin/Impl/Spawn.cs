using System;
using Rsf.Standin;
using UnityEngine;

namespace Rsf.Standin
{
    public static partial class RsfWorld
    {
        /// An unspawned entity proxy of a prefab path at a pose, or null (RsfHost: Entities.Create).
        public static Func<string, Vector3, Quaternion, BaseEntity> CreateEntity = (_, _, _) => null;
        /// Spawns a CreateEntity proxy on the server now; false when the server refused it.
        public static Func<BaseNetworkable, bool> Spawn = _ => false;
    }
}

public partial class GameManager
{
    public BaseEntity CreateEntity(string strPrefab, Vector3 pos = default, Quaternion rot = default, bool startActive = true) =>
        string.IsNullOrEmpty(strPrefab) ? null : RsfWorld.CreateEntity(strPrefab.ToLowerInvariant(), pos, rot);
}

/// The server spawns a plugin's entity at its proxy's pose (prefab state from truth; fields a plugin set
/// before Spawn other than the pose, e.g. OwnerID or skinID, stay in the proxy). Written without `virtual`: the
/// server's spawn does what vanilla's overrides add, so the generator drops them (ImplIndex.IsFinal) and then
/// makes it virtual as vanilla's is (ImplVirtual), so plugin classes still override it.
public partial class BaseNetworkable
{
    public void Spawn()
    {
        if (isSpawned) return;
        var be = this as BaseEntity;
        var (parent, bone) = be == null ? (null, 0u) : (be.parentEntity.ent_cached, be.parentBone);
        if (!RsfWorld.Spawn(this)) { Debug.LogWarning($"Spawn: the server did not spawn {PrefabName}"); return; }
        // Spawned at the world pose its proxy parent gave it, then parented (vanilla's OnParentSpawning order).
        if (parent != null && parent.isSpawned) be.SetParent(parent, bone, worldPositionStays: true);
    }
}

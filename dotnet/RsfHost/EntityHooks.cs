using Oxide.Core;
using Rsf.Standin;

namespace RsfHost;

/// The server's entity hook sites (crates/rsf-server/src/plugins/hooks.rs): Oxide's hook names and
/// arguments; damage goes through RustCore's I-hooks as the patched game calls them (Rust.opj).
static unsafe class EntityHooks
{
    /// 1 = a plugin returned non-null.
    public static bool Call(string hook, HookAbi* a)
    {
        var target = Entities.Of(*a->Ent);
        var by = a->Other == null ? null : Entities.Of(*a->Other) as BaseEntity;
        object? r;
        switch (hook)
        {
            case "OnEntityTakeDamage":
                var info = Hit(target, by, a->Hit);
                r = Interface.CallHook(target is BasePlayer ? "IOnBasePlayerHurt" : "IOnBaseCombatEntityHurt", target, info);
                CopyDamage(info, a->Hit);
                break;
            case "OnEntityDeath" or "OnPlayerDeath":
                r = Interface.CallHook(hook, target, Hit(target, by, a->Hit));
                break;
            // (player, info): the hit entity is `third`; damage in/out.
            case "OnPlayerAttack" or "OnHammerHit":
                var attack = Hit(a->Third == null ? null : Entities.Of(*a->Third), by, a->Hit);
                r = Interface.CallHook(hook, target, attack);
                CopyDamage(attack, a->Hit);
                break;
            // (target, other) in the order the server passes them.
            case "CanLootPlayer" or "CanMountEntity" or "OnEntityMounted" or "CanDismountEntity" or "OnEntityDismounted" or "OnOvenToggle":
                r = Interface.CallHook(hook, target, by);
                break;
            case "OnStructureUpgrade":
                r = Interface.CallHook(hook, target, by, (BuildingGrade.Enum)a->Prefab, a->Value);
                break;
            case "OnEntityKill":
                r = Interface.CallHook(hook, target);
                if (r == null && target is not BasePlayer) Entities.Destroyed(a->Ent->NetId);
                break;
            // (BasePlayer player, entity): the server passes the looter as `other`.
            case "CanLootEntity" or "OnLootEntity" or "OnLootEntityEnd":
                r = Interface.CallHook(hook, by, target);
                break;
            case "OnCollectiblePickup":
                r = Interface.CallHook(hook, target, by, a->Flag != 0);
                break;
            case "OnDispenserGather" or "OnDispenserBonus" or "OnDispenserGathered" or "OnDispenserBonusReceived" or "OnCollectiblePickedup":
                r = Gather.Call(hook, target, by, a);
                break;
            case "CanBuild":
                r = Interface.CallHook(hook, target, Building.Construction(a->Prefab), Building.Target(a, by));
                break;
            // (player, old, new): the server passes the values in `position`.
            case "OnPlayerHealthChange":
                r = Interface.CallHook(hook, target, a->Px, a->Py);
                break;
            case "OnEntityBuilt":
                r = a->Third == null ? null : Interface.CallHook(hook, target, Entities.Of(*a->Third)?.gameObject);
                break;
            default:
                r = Interface.CallHook(hook, target);
                break;
        }
        a->Flag = r is bool b ? (b ? 1 : 0) : -1;
        return r != null;
    }

    static void CopyDamage(HitInfo info, HitAbi* hit)
    {
        if (hit == null) return;
        for (var i = 0; i < Math.Min(hit->DamageLen, (uint)info.damageTypes.types.Length); i++) hit->Damage[i] = info.damageTypes.types[i];
    }

    static HitInfo Hit(BaseNetworkable? target, BaseEntity? by, HitAbi* hit)
    {
        var info = new HitInfo { Initiator = by, HitEntity = target as BaseEntity };
        if (hit == null) return info;
        for (var i = 0; i < Math.Min(hit->DamageLen, (uint)info.damageTypes.types.Length); i++) info.damageTypes.types[i] = hit->Damage[i];
        info.HitPositionWorld = new UnityEngine.Vector3(hit->Hx, hit->Hy, hit->Hz);
        info.HitBone = hit->HitBone;
        if (hit->WeaponPrefab != 0 && Entities.Prefabs.TryGetValue(hit->WeaponPrefab, out var w) && w.Type != null)
            info.WeaponPrefab = Proxy.Create(w.Type) as BaseEntity;
        return info;
    }
}

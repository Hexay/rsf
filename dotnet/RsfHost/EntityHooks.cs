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
            case "OnEntityDeath" or "OnPlayerDeath" or "CanBeWounded" or "OnPlayerWound":
                r = Interface.CallHook(hook, target, Hit(target, by, a->Hit));
                break;
            // (player, info): the hit entity is `third`; damage in/out.
            case "OnPlayerAttack" or "OnHammerHit" or "OnMeleeAttack":
                var attack = Hit(a->Third == null ? null : Entities.Of(*a->Third), by, a->Hit);
                r = Interface.CallHook(hook, target, attack);
                CopyDamage(attack, a->Hit);
                break;
            case "OnPatrolHelicopterTakeDamage":
                var heliHit = Hit(target, by, a->Hit);
                r = Interface.CallHook(hook, target, heliHit);
                CopyDamage(heliHit, a->Hit);
                break;
            // (fireball, entity, info): the hit entity is `third`.
            case "OnFireBallDamage":
                var burned = a->Third == null ? null : Entities.Of(*a->Third);
                var fire = Hit(burned, by, a->Hit);
                r = Interface.CallHook(hook, target, burned, fire);
                CopyDamage(fire, a->Hit);
                break;
            // (target, other) in the order the server passes them.
            case "CanLootPlayer" or "CanMountEntity" or "OnEntityMounted" or "CanDismountEntity" or "OnEntityDismounted" or "OnOvenToggle"
                or "OnCupboardAuthorize" or "OnCupboardDeauthorize" or "OnCupboardClearList" or "CanPickupEntity" or "OnStructureRepair":
                r = Interface.CallHook(hook, target, by);
                break;
            case "OnTurretTarget":
                r = Interface.CallHook(hook, target, by as BaseCombatEntity);
                break;
            case "OnCupboardAssign":
                r = Interface.CallHook(hook, target, a->Value, by);
                break;
            // (player, thrown entity, weapon).
            case "OnExplosiveThrown" or "OnExplosiveDropped":
                r = Interface.CallHook(hook, target, by, a->Third == null ? null : Entities.Of(*a->Third));
                break;
            case "CanMoveItem":
                r = MoveItem(target as BasePlayer, a);
                break;
            case "OnTeamCreated" or "OnTeamLeave" or "OnTeamAcceptInvite" or "OnTeamRejectInvite" or "OnTeamKick" or "OnTeamMemberInvite" or "OnTeamMemberPromote"
                or "OnTeamDisband" or "OnTeamDisbanded":
                r = Team(hook, target as BasePlayer, a);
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
                r = CollectiblePickup(target as CollectibleEntity, by, a);
                break;
            case "OnDispenserGather" or "OnDispenserBonus" or "OnDispenserGathered" or "OnDispenserBonusReceived" or "OnCollectiblePickedup" or "OnQuarryGather" or "OnSurveyGather":
                r = Gather.Call(hook, target, by, a);
                break;
            case "CanBuild":
                r = Interface.CallHook(hook, target, Building.Construction(a->Prefab), Building.Target(a, by));
                break;
            // (player, old, new): the server passes the values in `position`.
            case "OnPlayerHealthChange":
                r = Interface.CallHook(hook, target, a->Px, a->Py);
                break;
            case "OnPayForPlacement":
            case "CanAffordToPlace":
                r =Interface.CallHook(hook, by, target, Building.Construction(a->Prefab));
                break;
            case "OnEntityBuilt":
                r = a->Third == null ? null : Interface.CallHook(hook, target, Entities.Of(*a->Third)?.gameObject);
                break;
            case var _ when PlayerHooks.Names.Contains(hook):
                r = PlayerHooks.Call(hook, target, by, a);
                break;
            case var _ when ItemHooks.Names.Contains(hook):
                r = ItemHooks.Call(hook, target, by, a);
                break;
            case var _ when WorldHooks.Names.Contains(hook):
                r = WorldHooks.Call(hook, target, by, a);
                break;
            case var _ when InteractHooks.Names.Contains(hook):
                r = InteractHooks.Call(hook, target, by, a);
                break;
            case var _ when DeviceHooks.Names.Contains(hook):
                r = DeviceHooks.Call(hook, target, by, a);
                break;
            case var _ when CombatHooks.Names.Contains(hook):
                r = CombatHooks.Call(hook, target, by, a);
                break;
            default:
                r = Interface.CallHook(hook, target);
                break;
        }
        a->Flag = r is bool b ? (b ? 1 : 0) : -1;
        return r != null;
    }

    /// The item is the player proxy's (PlayerSync), found by uid; a loot item comes as `Item`
    /// (no parent: loot containers are not mirrored).
    static object? MoveItem(BasePlayer? player, HookAbi* a)
    {
        var inv = player?.inventory;
        var item = a->Item != null
            ? ItemManager.CreateByItemID(a->Item->ItemId, a->Item->Amount, a->Item->Skin)
            : new[] { inv?.containerMain, inv?.containerBelt, inv?.containerWear }
                .SelectMany(c => c?.itemList ?? new List<Item>()).FirstOrDefault(i => i.uid.Value == a->Value);
        if (item == null) return null;
        item.uid = new ItemId(a->Value);
        return Interface.CallHook("CanMoveItem", item, inv, new ItemContainerId(a->Value2), a->I0, a->I1, (ItemMoveModifier)a->I2);
    }

    /// `itemList` is the server's for this pickup; the amounts plugins leave go back (DoPickup gives `(int)amount`).
    static object? CollectiblePickup(CollectibleEntity? c, BaseEntity? by, HookAbi* a)
    {
        if (c == null) return null;
        var n = (int)a->ItemsLen;
        c.itemList = new ItemAmount[n];
        for (var i = 0; i < n; i++) c.itemList[i] = new ItemAmount(ItemManager.FindItemDefinition(a->Items[i].ItemId), a->Items[i].Amount);
        var r = Interface.CallHook("OnCollectiblePickup", c, by, a->Flag != 0);
        for (var i = 0; i < n && i < (c.itemList?.Length ?? 0); i++) a->Items[i].Amount = (int)c.itemList![i].amount;
        return r;
    }

    /// The `PlayerTeam` is read from the server by id (`Value2`); `Value` = the other SteamID.
    static object? Team(string hook, BasePlayer? player, HookAbi* a)
    {
        var team = hook == "OnTeamDisbanded"
            ? RelationshipManager.RsfDisbanded(a->Value2, a->Value)
            : RelationshipManager.ServerInstance?.FindTeam(a->Value2);
        if (team == null) return null;
        return hook switch
        {
            "OnTeamDisband" or "OnTeamDisbanded" => Interface.CallHook(hook, team),
            "OnTeamCreated" => Interface.CallHook(hook, player, team),
            "OnTeamRejectInvite" => Interface.CallHook(hook, player, team),
            "OnTeamKick" => Interface.CallHook(hook, team, player, a->Value),
            "OnTeamMemberInvite" => Interface.CallHook(hook, team, player, a->Value, a->I0 != 0),
            "OnTeamMemberPromote" => Interface.CallHook(hook, team, a->Value),
            _ => Interface.CallHook(hook, team, player),
        };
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

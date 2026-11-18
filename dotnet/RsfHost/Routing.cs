using System.Reflection;
using System.Text;
using HarmonyLib;
using Rsf.Standin;

namespace RsfHost;

/// Harmony routing (docs/server/PLUGINS.md § Harmony routing). The server's ports of patched
/// methods call Invoke, which calls the patched stand-in method; its stand-in body (Bridge.Original)
/// hands the arguments back through Host.Original, which runs the port. Slots per site mirror
/// crates/rsf-server/src/plugins/route.rs. Sites only plugins call (SetParent, Hurt, …) have no Invoke case.
static unsafe partial class Routing
{
    static HashSet<string> reported = new();
    /// The `Ret` of the last Original in this Invoke: a void site's answer (a gate's 1 = body reached).
    static double reached;

    /// `Type.Method(ParamType,…)`, the key crates/rsf-plugins/src/sites.rs matches.
    public static string Key(MethodBase m) =>
        $"{m.DeclaringType?.Name}.{m.Name}({string.Join(",", m.GetParameters().Select(p => p.ParameterType.Name))})";

    /// Reports patched methods to the server's site bitset (unknown keys are ignored there).
    public static void Refresh()
    {
        var now = Harmony.GetAllPatchedMethods().Select(Key).ToHashSet();
        foreach (var k in now.Where(k => !reported.Contains(k))) Host.HookSubscribed(k, true);
        foreach (var k in reported.Where(k => !now.Contains(k))) Host.HookSubscribed(k, false);
        reported = now;
    }

    /// false = no proxy to call it on (the server runs its port itself).
    public static bool Invoke(RouteAbi* a)
    {
        reached = 0;
        switch (a->Site.ToString())
        {
            case Sites.Teleport:
                if (Entities.Find(a->Ent) is not BasePlayer p) return false;
                p.Teleport(new UnityEngine.Vector3(a->Vec[0], a->Vec[1], a->Vec[2]));
                break;
            case Sites.SignalBroadcast:
                if (Entities.Find(a->Ent) is not BaseEntity e) return false;
                var source = a->I[1] == 0 ? null : Players.OfId((ulong)a->I[1]).Connection;
                e.SignalBroadcast((BaseEntity.Signal)a->I[0], a->S0.ToString(), source, a->S1.ToString(), a->F[0]);
                break;
            case Sites.EffectSend:
                EffectNetwork.Send(Effect(a));
                break;
            case Sites.ItemOwnership:
                if (Entities.Find(a->Other) is not BasePlayer owner || ItemManager.CreateByItemID((int)a->I[0]) is not { } item) return false;
                item.uid = new ItemId { Value = a->Ent };
                var token = a->S0.ToString();
                item.SetItemOwnership(owner, new Translate.Phrase(token, token));
                break;
            case Sites.CanBeLooted:
                if (Entities.Find(a->Ent) is not BasePlayer target || Entities.Find(a->Other) is not BasePlayer looter) return false;
                a->Ret = target.CanBeLooted(looter) ? 1 : 0;
                return true;
            case Sites.ScaledDuration:
                if (ItemManager.bpList?.FirstOrDefault(b => b.targetItem?.itemid == (int)a->I[0]) is not { } bp) return false;
                a->Ret = ItemCrafter.GetScaledDuration(bp, a->F[0], false);
                return true;
            case Sites.DoPickup:
                if (Entities.Find(a->Ent) is not CollectibleEntity c || Entities.Find(a->Other) is not BasePlayer picker) return false;
                c.DoPickup(picker, a->I[0] != 0);
                break;
            case Sites.GiveResourceFromItem or Sites.AssignFinishBonus:
                if (Dispenser(a->Ent) is not { } d || Entities.Find(a->Other) is not BasePlayer gatherer) return false;
                if (a->Site.ToString() == Sites.AssignFinishBonus) d.AssignFinishBonus(gatherer, a->F[0], null);
                else d.GiveResourceFromItem(gatherer, new ItemAmount(ItemManager.FindItemDefinition((int)a->I[0])), a->F[0], a->F[1], null);
                break;
            case Sites.SayImpl:
                if (Entities.Find(a->Other) is not BasePlayer talker) return false;
                var said = new ConsoleSystem.Arg(ConsoleSystem.Option.Server.FromConnection(talker.Connection), "chat.say " + a->S0.ToString());
                ConVar.Chat.sayImpl((ConVar.Chat.ChatChannel)a->I[0], said);
                break;
            case Sites.Broadcast:
                ConVar.Chat.Broadcast(a->S0.ToString(), a->S1.ToString(), a->S2.ToString(), (ulong)a->I[0]);
                break;
            case Sites.PlayerInit:
                if (Entities.Player(a->Ent, (ulong)a->I[0]) is not { } joining) return false;
                // OfId's first sight names it by its id; vanilla's PlayerInit names it from the connection.
                joining.displayName = joining.name = joining.Connection.username = a->S0.ToString();
                joining.PlayerInit(joining.Connection);
                break;
            case Sites.AutomatedSave:
                if (SingletonComponent<SaveRestore>.Instance is not { } saver) return false;
                saver.DoAutomatedSave(a->I[0] != 0);
                break;
            case Sites.Load:
                a->Ret = SaveRestore.Load(a->S0.ToString(), a->I[0] != 0) ? 1 : 0;
                return true;
            case Sites.OpenConnection:
                if (SingletonComponent<ServerMgr>.Instance is not { } mgr) return false;
                mgr.OpenConnection(a->I[0] != 0);
                break;
            case Sites.StartupShared:
                if (SingletonComponent<Bootstrap>.Instance is not { } boot) return false;
                boot.StartupShared();
                break;
            case Sites.CombatDie:
                if (Entities.Find(a->Ent) is not BaseCombatEntity dying) return false;
                baseDie(dying, new HitInfo { Initiator = Entities.Find(a->Other) as BaseEntity, HitEntity = dying });
                break;
            case Sites.OnDisconnected:
                if (Entities.Find(a->Ent) is not BasePlayer leaving) return false;
                leaving.OnDisconnected();
                break;
            case Sites.ShouldDropActiveItem:
                if (Entities.Find(a->Ent) is not BasePlayer holder) return false;
                a->Ret = holder.ShouldDropActiveItem() ? 1 : 0;
                return true;
            default:
                if (!InvokeMore(a)) return false;
                break;
        }
        a->Ret = reached;
        return true;
    }

    /// `BaseCombatEntity.Die` called non-virtually (a player proxy's own Die is BasePlayer.Die, another site),
    /// as vanilla's `base.Die` reaches it.
    static readonly Action<BaseCombatEntity, HitInfo> baseDie = NonVirtual();

    static Action<BaseCombatEntity, HitInfo> NonVirtual()
    {
        var m = typeof(BaseCombatEntity).GetMethod(nameof(BaseCombatEntity.Die), [typeof(HitInfo)])!;
        var dm = new System.Reflection.Emit.DynamicMethod("BaseCombatEntityDie", null, [typeof(BaseCombatEntity), typeof(HitInfo)], typeof(Routing).Module, true);
        var il = dm.GetILGenerator();
        il.Emit(System.Reflection.Emit.OpCodes.Ldarg_0);
        il.Emit(System.Reflection.Emit.OpCodes.Ldarg_1);
        il.Emit(System.Reflection.Emit.OpCodes.Call, m);
        il.Emit(System.Reflection.Emit.OpCodes.Ret);
        return dm.CreateDelegate<Action<BaseCombatEntity, HitInfo>>();
    }

    /// The entity's ResourceDispenser component (added on first use: proxies carry none).
    static ResourceDispenser? Dispenser(ulong id) => Entities.Find(id) is BaseEntity e
        ? e.gameObject.GetComponent<ResourceDispenser>() ?? e.gameObject.AddComponent<ResourceDispenser>()
        : null;

    static Effect Effect(RouteAbi* a) => new()
    {
        pooledString = a->S0.ToString(),
        source = (ulong)a->I[0],
        bone = (uint)a->I[1],
        worldPos = new UnityEngine.Vector3(a->Vec[0], a->Vec[1], a->Vec[2]),
        worldNrm = new UnityEngine.Vector3(a->Vec2[0], a->Vec2[1], a->Vec2[2]),
        entity = new NetworkableId(a->Other),
    };

    /// Bridge.Original: a routed method's stand-in body, with the arguments its prefixes left; the port's result.
    public static double Original(string site, object instance, object?[] args)
    {
        var call = new RouteAbi();
        string s0 = "", s1 = "", s2 = "";
        StorageContainer? filled = null;
        call.Ent = instance switch
        {
            BaseNetworkable n => n.net?.ID.Value ?? 0,
            Item i => i.uid.Value,
            ResourceDispenser d => d.gameObject?.GetComponent<BaseEntity>()?.net?.ID.Value ?? 0,
            _ => 0,
        };
        if (instance is not (null or SaveRestore or ServerMgr or Bootstrap) && call.Ent == 0 || Host.Api.Original == null) return 0;
        switch (site)
        {
            case Sites.Teleport:
                var v = (UnityEngine.Vector3)args[0]!;
                (call.Vec[0], call.Vec[1], call.Vec[2]) = (v.x, v.y, v.z);
                break;
            case Sites.SignalBroadcast:
                call.I[0] = (int)(BaseEntity.Signal)args[0]!;
                s0 = args[1] as string ?? "";
                call.I[1] = (long)((args[2] as Network.Connection)?.userid ?? 0);
                s1 = args[3] as string ?? "";
                call.F[0] = (float)args[4]!;
                break;
            case Sites.EffectSend:
                if (args[0] is not Effect fx) return 0;
                s0 = fx.pooledString ?? "";
                (call.I[0], call.I[1]) = ((long)fx.source, fx.bone);
                (call.Vec[0], call.Vec[1], call.Vec[2]) = (fx.worldPos.x, fx.worldPos.y, fx.worldPos.z);
                (call.Vec2[0], call.Vec2[1], call.Vec2[2]) = (fx.worldNrm.x, fx.worldNrm.y, fx.worldNrm.z);
                call.Other = fx.entity.Value;
                break;
            case Sites.ItemOwnership:
                call.Other = (args[0] as BaseNetworkable)?.net?.ID.Value ?? 0;
                call.I[0] = (instance as Item)?.info?.itemid ?? 0;
                s0 = (args[1] as Translate.Phrase)?.token ?? "";
                break;
            case Sites.CanBeLooted:
                call.Other = (args[0] as BaseNetworkable)?.net?.ID.Value ?? 0;
                break;
            case Sites.ScaledDuration:
                call.I[0] = (args[0] as ItemBlueprint)?.targetItem?.itemid ?? 0;
                call.F[0] = (float)args[1]!;
                break;
            case Sites.DoPickup:
                call.Other = (args[0] as BaseNetworkable)?.net?.ID.Value ?? 0;
                call.I[0] = (bool)args[1]! ? 1 : 0;
                break;
            case Sites.GiveResourceFromItem:
                call.Other = (args[0] as BaseNetworkable)?.net?.ID.Value ?? 0;
                call.I[0] = (args[1] as ItemAmount)?.itemid ?? 0;
                (call.F[0], call.F[1]) = ((float)args[2]!, (float)args[3]!);
                break;
            case Sites.AssignFinishBonus:
                call.Other = (args[0] as BaseNetworkable)?.net?.ID.Value ?? 0;
                call.F[0] = (float)args[1]!;
                break;
            case Sites.SetParent:
                call.Other = (args[0] as BaseNetworkable)?.net?.ID.Value ?? 0;
                if (args[0] != null && call.Other == 0) return 0;
                call.I[0] = (uint)args[1]!;
                call.I[1] = ((bool)args[2]! ? 1 : 0) | ((bool)args[3]! ? 2 : 0);
                break;
            case Sites.Hurt:
                call.F[0] = (float)args[0]!;
                call.I[0] = (int)(Rust.DamageType)args[1]!;
                call.Other = (args[2] as BaseNetworkable)?.net?.ID.Value ?? 0;
                call.I[1] = (bool)args[3]! ? 1 : 0;
                break;
            case Sites.SayImpl:
                call.I[0] = (int)(ConVar.Chat.ChatChannel)args[0]!;
                if (args[1] is not ConsoleSystem.Arg arg || arg.Connection?.player is not BaseNetworkable talker) return 0;
                call.Other = talker.net?.ID.Value ?? 0;
                s0 = arg.FullString.ToString();
                break;
            case Sites.Broadcast:
                (s0, s1, s2) = (args[0] as string ?? "", args[1] as string ?? "", args[2] as string ?? "");
                call.I[0] = (long)(ulong)args[3]!;
                break;
            case Sites.PlayerInit:
                call.I[0] = (long)((args[0] as Network.Connection)?.userid ?? 0);
                break;
            case Sites.AutomatedSave or Sites.OpenConnection:
                call.I[0] = (bool)args[0]! ? 1 : 0;
                break;
            case Sites.Load:
                s0 = args[0] as string ?? "";
                call.I[0] = (bool)args[1]! ? 1 : 0;
                break;
            case Sites.SpawnLoot or Sites.PopulateLoot:
                filled = instance as StorageContainer;
                if (filled == null) return 0;
                ContainerSync.BeforeServerFill(filled);
                break;
            case Sites.EndLooting or Sites.LootClear or Sites.EnsureDismounted or Sites.Die or Sites.StartCooking or Sites.StopCooking or Sites.CanBuild
                or Sites.OnDisconnected or Sites.ShouldDropActiveItem:
                break;
            case Sites.CombatDie:
                call.Other = (args[0] as HitInfo)?.Initiator?.net?.ID.Value ?? 0;
                break;
            case Sites.Kill:
                call.I[0] = (int)(BaseNetworkable.DestroyMode)args[0]!;
                break;
            case Sites.LimitNetworking:
                call.I[0] = (bool)args[0]! ? 1 : 0;
                break;
            case Sites.DismountPlayer:
                call.Other = (args[0] as BaseNetworkable)?.net?.ID.Value ?? 0;
                if (call.Other == 0) return 0;
                call.I[0] = (bool)args[1]! ? 1 : 0;
                break;
            default:
                if (!OriginalMore(site, instance, args, ref call, ref s0, ref s1)) return 0;
                break;
        }
        // The prefixes' proxy writes reach the server before the body runs (rsf-server View::own_body).
        WriteBack.Flush();
        byte[] site8 = Encoding.UTF8.GetBytes(site), b0 = Encoding.UTF8.GetBytes(s0), b1 = Encoding.UTF8.GetBytes(s1), b2 = Encoding.UTF8.GetBytes(s2);
        fixed (byte* ps = site8, p0 = b0, p1 = b1, p2 = b2)
        {
            call.Site = new Str { Ptr = ps, Len = (nuint)site8.Length };
            call.S0 = new Str { Ptr = p0, Len = (nuint)b0.Length };
            call.S1 = new Str { Ptr = p1, Len = (nuint)b1.Length };
            call.S2 = new Str { Ptr = p2, Len = (nuint)b2.Length };
            Host.Api.Original(&call);
        }
        if (filled != null) ContainerSync.AfterServerFill(filled);
        // The port may have changed them: postfixes and the write-back see the server's state.
        NetGroups.Epoch++;
        if (call.Ent != 0 && instance is BaseNetworkable) Entities.Find(call.Ent);
        foreach (var a in args)
            if (a is BaseNetworkable { net: { } n }) Entities.Find(n.ID.Value);
        return reached = call.Ret;
    }
}

using Oxide.Core;
using Rsf.Standin;

namespace RsfHost;

/// Item hooks (OnDispenser*: the entity's `ResourceDispenser`, attached to its proxy on first use;
/// OnCollectiblePickedup: the collectible; OnQuarryGather: the quarry, no player) with a host-side Item of the server's; what plugins leave in it goes
/// back through `HookAbi.Item`.
static unsafe class Gather
{
    public static object? Call(string hook, BaseNetworkable? target, BaseEntity? player, HookAbi* a)
    {
        if (a->Item == null || target == null) return null;
        var item = ItemManager.CreateByItemID(a->Item->ItemId, a->Item->Amount, a->Item->Skin);
        if (item == null) return null;
        object first = hook.StartsWith("OnDispenser") ? Dispenser(target, a->Flag) : target;
        var r = hook is "OnQuarryGather" or "OnSurveyGather" ? Interface.CallHook(hook, target, item) : Interface.CallHook(hook, first, player, item);
        // AssignFinishBonus: a returned Item replaces the bonus item.
        if (hook == "OnDispenserBonus" && r is Item other) item = other;
        if (item.info != null) *a->Item = new HookItem { ItemId = item.info.itemid, Amount = item.amount, Skin = item.skin };
        return r;
    }

    static ResourceDispenser Dispenser(BaseNetworkable target, int gatherType)
    {
        var go = target.gameObject;
        var d = go.GetComponent<ResourceDispenser>() ?? (ResourceDispenser)go.Attach(new ResourceDispenser(default(Chain)));
        d.gatherType = (ResourceDispenser.GatherType)gatherType;
        return d;
    }
}

/// CanBuild's `Construction` and `Construction.Target`, as far as the server passes them.
static unsafe class Building
{
    static readonly Dictionary<uint, Construction> constructions = new();

    public static Construction Construction(uint prefabId)
    {
        if (constructions.TryGetValue(prefabId, out var c)) return c;
        var path = Entities.Prefabs.TryGetValue(prefabId, out var p) ? p.Path : StringPool.Get(prefabId);
        c = new Construction(default(Chain)) { prefabID = prefabId, fullName = path };
        constructions[prefabId] = c;
        return c;
    }

    public static Construction.Target Target(HookAbi* a, BaseEntity? player) => new()
    {
        valid = true,
        entity = a->Third == null ? null : Entities.Of(*a->Third) as BaseEntity,
        position = new UnityEngine.Vector3(a->Px, a->Py, a->Pz),
        player = player as BasePlayer,
    };
}

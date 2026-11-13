using System.Reflection;
using System.Runtime.InteropServices;
using Rsf.Standin;

namespace RsfHost;

/// Mirrors crates/rsf-plugins/src/player.rs `ItemInfo`.
[StructLayout(LayoutKind.Sequential)]
public struct ItemInfo
{
    public ulong Uid, Skin;
    public int ItemId, Amount, Container, Slot;
    public float Condition, MaxCondition;
    /// The item's held entity's net id (0 = none).
    public ulong Held;
}

/// A player proxy's metabolism and inventory from the server (once per managed call that sees it), and plugin
/// writes to its metabolism values back (EntityWrite.Metabolism). Inventory is read-only here: gives go through
/// GiveItem (Writes.cs); other item edits stay in the proxy.
static unsafe class PlayerSync
{
    /// crates/rsf-plugins/src/player.rs METABOLISM order.
    static readonly FieldInfo[] attrs = new[]
    {
        "calories", "hydration", "heartrate", "poison", "radiation_level", "radiation_poison", "temperature",
        "oxygen", "bleeding", "wetness", "dirtyness", "comfort", "pending_health",
    }.Select(n => typeof(PlayerMetabolism).GetField(n, BindingFlags.Public | BindingFlags.Instance)!).ToArray();

    sealed class State
    {
        public int Epoch = -1;
        public ulong NetId;
        public float[] Values = Array.Empty<float>();
        public ItemInfo[] Items = Array.Empty<ItemInfo>();
    }

    static readonly Dictionary<BasePlayer, State> states = new(ReferenceEqualityComparer.Instance);

    public static void Refresh(BasePlayer p, ulong netId)
    {
        if (!states.TryGetValue(p, out var s)) states[p] = s = new State();
        if (s.Epoch == NetGroups.Epoch) return;
        s.Epoch = NetGroups.Epoch;
        s.NetId = netId;
        ulong user = p.userID;
        if (p.metabolism != null && Host.Api.Metabolism != null)
        {
            var m = new float[attrs.Length * 3];
            fixed (float* f = m)
                if (Host.Api.Metabolism(user, f, (nuint)attrs.Length) == 1)
                {
                    for (var i = 0; i < attrs.Length; i++)
                        if (attrs[i].GetValue(p.metabolism) is MetabolismAttribute a) (a.value, a.min, a.max) = (m[i * 3], m[i * 3 + 1], m[i * 3 + 2]);
                    s.Values = Current(p);
                }
        }
        if (Host.Api.Inventory == null) return;
        var items = Host.Fill<ItemInfo>(64, (b, cap) => Host.Api.Inventory(user, b, cap));
        if (items.AsSpan().SequenceEqual(s.Items)) return;
        s.Items = items;
        Rebuild(p, items);
    }

    /// Changed metabolism values since the last refresh go back to the server.
    public static void Flush()
    {
        foreach (var (p, s) in states)
        {
            if (s.Values.Length == 0 || p.metabolism == null) continue;
            var now = Current(p);
            for (var i = 0; i < now.Length; i++)
                if (now[i] != s.Values[i])
                    Host.Write(new EntityWrite { NetId = s.NetId, Kind = EntityWrite.Metabolism, NewFlags = i, X = now[i] });
            s.Values = now;
        }
    }

    static float[] Current(BasePlayer p) =>
        attrs.Select(f => f.GetValue(p.metabolism) is MetabolismAttribute a ? a.value : 0f).ToArray();

    static void Rebuild(BasePlayer p, ItemInfo[] items)
    {
        if (p.inventory is not { } inv) return;
        var containers = new[] { inv.containerMain, inv.containerBelt, inv.containerWear };
        foreach (var c in containers) c?.itemList?.Clear();
        foreach (var i in items)
        {
            if (i.Container is < 0 or > 2 || containers[i.Container] is not { } c) continue;
            var item = ItemManager.CreateByItemID(i.ItemId, i.Amount, i.Skin);
            if (item == null) continue;
            item.uid = new ItemId(i.Uid);
            item.position = i.Slot;
            item.parent = c;
            item.heldEntity.uid = new NetworkableId(i.Held);
            if (i.MaxCondition > 0) (item._condition, item._maxCondition) = (i.Condition, i.MaxCondition);
            (c.itemList ??= new List<Item>()).Add(item);
        }
    }
}

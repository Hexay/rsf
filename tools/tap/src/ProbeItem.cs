using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using HarmonyLib;

namespace Rsf.Tap
{
    /// <summary>
    /// Items in a vector, in the form rsf-server's bench reads (docs/net/PROBES.md § Vectors, Items): an Item or
    /// ItemContainer is an id-less node holding <see cref="Fields"/>; an arg names one as `{"item": uid}` /
    /// `{"container": uid}`, an ItemDefinition as `{"itemid": n}`.
    /// </summary>
    internal static class ProbeItem
    {
        public static bool IsArg(Type t) => t == typeof(Item) || t == typeof(ItemContainer) || t == typeof(ItemDefinition);

        public static bool Is(object o) => o is Item || o is ItemContainer;

        /// Appends an arg's reference; false for anything else.
        public static bool Append(StringBuilder sb, object o)
        {
            switch (o)
            {
                case Item i: Ref(sb, "item", i.uid.Value); return true;
                case ItemContainer c: Ref(sb, "container", c.uid.Value); return true;
                case ItemDefinition d:
                    sb.Append("{\"itemid\":");
                    ProbeValue.Append(sb, d.itemid);
                    sb.Append('}');
                    return true;
                default: return false;
            }
        }

        private static void Ref(StringBuilder sb, string kind, ulong uid)
        {
            sb.Append("{\"").Append(kind).Append("\":");
            ProbeValue.Append(sb, uid);
            sb.Append('}');
        }

        /// What an item node leads to: its container and contents, a container's items, parent and owners.
        public static IEnumerable<object> Edges(object o)
        {
            if (o is Item i) return new object[] { i.parent, i.contents };
            if (o is ItemContainer c) return new object[] { c.parent, c.entityOwner, c.playerOwner }.Concat(c.itemList ?? new List<Item>());
            return Array.Empty<object>();
        }

        private static readonly string[] ItemFields =
        {
            "uid", "amount", "position", "flags", "dirty", "isServer", "skin", "iconImageId", "name", "text", "_condition",
            "_maxCondition", "fuel", "cookTimeLeft", "radioactivity", "removeTime",
        };
        private static readonly string[] ContainerFields =
        {
            "uid", "flags", "allowedContents", "capacity", "dirty", "temperature", "isServer", "maxStackSize", "containerVolume",
        };

        /// The fields the bench rebuilds an item or container from (vector/item_graph.rs), whatever the probe's `state` names.
        public static IEnumerable<(string, object)> Fields(object o)
        {
            if (o is Item i) yield return ("info", i.info == null ? null : (object)i.info.itemid);
            foreach (var f in o is Item ? ItemFields : o is ItemContainer ? ContainerFields : Array.Empty<string>())
                yield return (f, ProbeValue.Walk(o, new[] { f }, 0));
        }
    }
}

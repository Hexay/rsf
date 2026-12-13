using System;
using System.Collections.Generic;
using System.Reflection;
using System.Text;
using HarmonyLib;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// Values <see cref="ProbeValue.Append"/> has no case for, by runtime type (docs/net/PROBES.md § Record): an object with
    /// an identity as its id, a wrapper as what it holds, a plain struct as its fields, else <see cref="Unrecorded"/>.
    /// No game code runs but a prefab ref's path and a phrase's text, the getters `ProbeStruct` always read; a Rigidbody's
    /// are Unity's.
    /// </summary>
    internal static class ProbeForms
    {
        private static readonly Dictionary<Type, Action<StringBuilder, object>> ByType = new Dictionary<Type, Action<StringBuilder, object>>();

        public static void Append(StringBuilder sb, object o)
        {
            var type = o.GetType();
            if (!ByType.TryGetValue(type, out var form)) ByType[type] = form = Of(type, o);
            form(sb, o);
        }

        private static Action<StringBuilder, object> Of(Type type, object sample)
        {
            switch (sample)
            {
                case Item _: return (sb, o) => ProbeValue.Append(sb, ((Item)o).uid.Value);
                case ItemContainer _: return Container;
                case Rigidbody _: return Body;
                case ItemDefinition _: return (sb, o) => ProbeValue.Append(sb, ((ItemDefinition)o).itemid);
                case Network.Networkable _: return (sb, o) => ProbeValue.Append(sb, ((Network.Networkable)o).ID.Value);
                case Network.Connection _: return (sb, o) => ProbeValue.Append(sb, ((Network.Connection)o).userid);
                case IOEntity.IORef _: return (sb, o) => ProbeValue.Append(sb, ((IOEntity.IORef)o).entityRef);
                case Rust.DamageTypeList _: return (sb, o) => ProbeValue.Append(sb, ((Rust.DamageTypeList)o).types);
                // resourcePath logs an error for an unset ref
                case GameObjectRef _: return (sb, o) => ProbeValue.Append(sb, ((GameObjectRef)o).isValid ? ((GameObjectRef)o).resourcePath : "");
                case Bounds _: return Box;
            }
            if (ProbeStruct.IsPhrase(type)) return ProbeStruct.Phrase;
            if (type.IsGenericType && type.GetGenericTypeDefinition() == typeof(EncryptedValue<>)) return Inner(AccessTools.Field(type, "_value"));
            if (ProbeStruct.Is(type)) return ProbeStruct.Append;
            var fields = type.GetFields(BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic);
            if (type.IsValueType && fields.Length == 1) return Inner(fields[0]);
            return (sb, o) => new Unrecorded(type).Append(sb);
        }

        private static Action<StringBuilder, object> Inner(FieldInfo f) => (sb, o) => ProbeValue.Append(sb, f.GetValue(o));

        private static void Object(StringBuilder sb, params (string Key, object Value)[] fields)
        {
            sb.Append('{');
            var first = true;
            foreach (var (key, value) in fields) ProbeValue.Field(sb, ref first, key, value);
            sb.Append('}');
        }

        private static void Box(StringBuilder sb, object o) => Object(sb, ("center", ((Bounds)o).center), ("extents", ((Bounds)o).extents));

        private static void Body(StringBuilder sb, object o)
        {
            var b = (Rigidbody)o;
            if (!b) new Unrecorded(typeof(Rigidbody), "destroyed").Append(sb);
            else
                Object(sb, ("linearVelocity", b.linearVelocity), ("angularVelocity", b.angularVelocity), ("position", b.position),
                    ("rotation", b.rotation), ("sleeping", b.IsSleeping()), ("isKinematic", b.isKinematic));
        }

        private static readonly AccessTools.FieldRef<Item, float> Condition = AccessTools.FieldRefAccess<Item, float>("_condition");
        private static readonly AccessTools.FieldRef<Item, float> MaxCondition = AccessTools.FieldRefAccess<Item, float>("_maxCondition");

        /// Its items in list order with their own contents; `parent` is never followed, so this ends.
        private static void Container(StringBuilder sb, object o)
        {
            var c = (ItemContainer)o;
            sb.Append("{\"uid\":").Append(c.uid.Value).Append(",\"capacity\":").Append(c.capacity).Append(",\"flags\":").Append((long)c.flags).Append(",\"items\":");
            if (c.itemList == null) sb.Append("null");
            else
            {
                sb.Append('[');
                for (var i = 0; i < c.itemList.Count; i++)
                {
                    if (i > 0) sb.Append(',');
                    var it = c.itemList[i];
                    if (it == null) sb.Append("null");
                    else
                        Object(sb, ("uid", it.uid.Value), ("info", it.info), ("amount", it.amount), ("position", it.position), ("_condition", Condition(it)),
                            ("_maxCondition", MaxCondition(it)), ("flags", it.flags), ("skin", it.skin), ("contents", it.contents));
                }
                sb.Append(']');
            }
            sb.Append('}');
        }
    }
}

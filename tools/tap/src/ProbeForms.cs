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
    /// Fields only, so no game code runs; a prefab ref's path and a phrase's text are the getters `ProbeStruct` already reads.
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
                case ItemContainer _: return (sb, o) => ProbeValue.Append(sb, ((ItemContainer)o).uid.Value);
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

        private static void Box(StringBuilder sb, object o)
        {
            var b = (Bounds)o;
            sb.Append("{\"center\":");
            ProbeValue.Append(sb, b.center);
            sb.Append(",\"extents\":");
            ProbeValue.Append(sb, b.extents);
            sb.Append('}');
        }
    }
}

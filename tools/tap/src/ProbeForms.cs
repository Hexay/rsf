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

        private static readonly HashSet<Type> Classes = new HashSet<Type>
        {
            typeof(Item), typeof(ItemContainer), typeof(ItemDefinition), typeof(Network.Networkable), typeof(Network.Connection), typeof(IOEntity.IORef),
            typeof(Rust.DamageTypeList), typeof(GameObjectRef), typeof(WeatherPreset), typeof(Rigidbody), typeof(Bounds),
        };

        /// Whether a parameter declared `t` has a form here, so `args` records it.
        public static bool IsArg(Type t) => Classes.Contains(t) || typeof(IEntityRef).IsAssignableFrom(t) || ProbeValue.OneField(t) != null
            || t.IsGenericType && t.GetGenericTypeDefinition() == typeof(EncryptedValue<>);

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
                case WeatherPreset _: return Preset;
                case Bounds _: return Box;
                case IntPtr _: return (sb, o) => Unrecorded.Handle((IntPtr)o != IntPtr.Zero).Append(sb);
                case Rust.Ai.Gen2.FSMPayload _: return Payload;
                case RaycastHit _: return Hit;
                case Spawnable _: return Spawned;
                case MannequinPose _: return (sb, o) => ProbeValue.Append(sb, ((MannequinPose)o).name);
                case SamSite.SamTargetType _: return FieldsOf(type);
                case ProtoBuf.PersistantPlayer _: return Learned;
            }
            if (ProbeStruct.IsPhrase(type)) return ProbeStruct.Phrase;
            if (type.IsGenericType && type.GetGenericTypeDefinition() == typeof(EncryptedValue<>)) return Inner(AccessTools.Field(type, "_value"));
            // its `updateValue` delegate is left out
            if (type.IsGenericType && type.GetGenericTypeDefinition() == typeof(TimeCachedValue<>)) return FieldsOf(type);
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

        private static void Learned(StringBuilder sb, object o)
        {
            var p = (ProtoBuf.PersistantPlayer)o;
            Object(sb, ("unlockedItems", p.unlockedItems), ("protocolVersion", p.protocolVersion));
        }

        private static void Box(StringBuilder sb, object o) => Object(sb, ("center", ((Bounds)o).center), ("extents", ((Bounds)o).extents));

        private static void Payload(StringBuilder sb, object o)
        {
            var p = (Rust.Ai.Gen2.FSMPayload)o;
            Object(sb, ("position", p.position), ("velocity", p.velocity), ("entity", p.entity), ("hitInfo", p.hitInfo));
        }

        private static void Hit(StringBuilder sb, object o)
        {
            var h = (RaycastHit)o;
            Object(sb, ("point", h.point), ("normal", h.normal), ("distance", h.distance), ("collider", h.collider ? h.collider : null));
        }

        private static readonly FieldInfo[] SpawnFields = Array.ConvertAll(
            new[] { "ForceSpawnOnly", "CanSpawnInSafeZone", "SpawnIndividual", "SpawnPosition", "SpawnRotation" }, f => AccessTools.Field(typeof(Spawnable), f));

        private static void Spawned(StringBuilder sb, object o)
        {
            var from = ((Spawnable)o).Population;
            var first = true;
            sb.Append('{');
            ProbeValue.Field(sb, ref first, "Population", from ? from.name : null);
            foreach (var f in SpawnFields) ProbeValue.Field(sb, ref first, f.Name, f.GetValue(o));
            sb.Append('}');
        }

        private static Action<StringBuilder, object> FieldsOf(Type type)
        {
            var fs = Array.FindAll(type.GetFields(BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic), f => !typeof(Delegate).IsAssignableFrom(f.FieldType));
            return (sb, o) => Object(sb, Array.ConvertAll(fs, f => (f.Name, f.GetValue(o))));
        }

        /// Its index in `Climate.WeatherPresets`; one the climate made itself is -1 and its numbers.
        private static void Preset(StringBuilder sb, object o)
        {
            var climate = SingletonComponent<Climate>.Instance;
            var all = ReferenceEquals(climate, null) ? null : climate.WeatherPresets;
            var index = all == null ? -1 : Array.FindIndex(all, p => ReferenceEquals(p, o));
            sb.Append("{\"preset\":").Append(index);
            if (index < 0) Numbers(sb, o);
            sb.Append('}');
        }

        private static void Numbers(StringBuilder sb, object o)
        {
            var first = false;
            foreach (var f in o.GetType().GetFields(BindingFlags.Instance | BindingFlags.Public))
            {
                var t = f.FieldType;
                if (t.IsPrimitive || t.IsEnum || ProbeStruct.Is(t)) ProbeValue.Field(sb, ref first, f.Name, f.GetValue(o));
                else if (t.Name.StartsWith("TOD_", StringComparison.Ordinal) && f.GetValue(o) is object part)
                    foreach (var g in t.GetFields(BindingFlags.Instance | BindingFlags.Public))
                        if (g.FieldType.IsPrimitive) ProbeValue.Field(sb, ref first, f.Name + "." + g.Name, g.GetValue(part));
            }
        }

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

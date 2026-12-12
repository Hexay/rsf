using System.Collections;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Text.Json;

namespace UiOracle;

/// <summary>
/// JSON keyed by C# field names → the install's own types, by reflection. Floats are "0x" + their bits
/// (or a plain number); a field of a UnityEngine.Object type goes to `reference`.
/// </summary>
internal sealed class TmpJson(Func<Type, JsonElement, object?> reference)
{
    const BindingFlags Any = BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.DeclaredOnly;

    public static FieldInfo? Field(Type? type, string name)
    {
        for (; type is not null; type = type.BaseType)
        {
            if (type.GetField(name, Any) is { } f) return f;
        }
        return null;
    }

    /// Properties with no field of that name are skipped: a dump holds more than the build's class does.
    public void SetFields(object target, JsonElement e)
    {
        foreach (var p in e.EnumerateObject())
        {
            if (Field(target.GetType(), p.Name) is { } f) f.SetValue(target, Value(f.FieldType, p.Value));
        }
    }

    public object? Value(Type type, JsonElement e)
    {
        if (typeof(UnityEngine.Object).IsAssignableFrom(type)) return reference(type, e);
        if (type == typeof(float)) return Floats.Decode(e);
        if (type == typeof(string)) return e.GetString();
        if (type == typeof(bool)) return e.ValueKind == JsonValueKind.Number ? e.GetInt32() != 0 : e.GetBoolean();
        if (type == typeof(int)) return e.GetInt32();
        if (type == typeof(uint)) return e.GetUInt32();
        if (type == typeof(byte)) return e.GetByte();
        if (type == typeof(ushort)) return e.GetUInt16();
        if (type == typeof(char)) return (char)e.GetInt32();
        if (type.IsEnum) return Enum.ToObject(type, e.GetInt64());
        if (e.ValueKind == JsonValueKind.Null) return null;
        if (type.IsArray)
        {
            var element = type.GetElementType()!;
            var array = Array.CreateInstance(element, e.GetArrayLength());
            int i = 0;
            foreach (var item in e.EnumerateArray()) array.SetValue(Value(element, item), i++);
            return array;
        }
        if (type.IsGenericType && type.GetGenericTypeDefinition() == typeof(List<>))
        {
            var element = type.GetGenericArguments()[0];
            var list = (IList)Activator.CreateInstance(type)!;
            foreach (var item in e.EnumerateArray()) list.Add(Value(element, item));
            return list;
        }
        if (e.ValueKind != JsonValueKind.Object) throw new ArgumentException($"no JSON form for {type} from {e.ValueKind}");
        object o = type.IsValueType || type.GetConstructor(Any, Type.EmptyTypes) is not null ? Activator.CreateInstance(type, nonPublic: true)! : RuntimeHelpers.GetUninitializedObject(type);
        SetFields(o, e);
        return o;
    }
}

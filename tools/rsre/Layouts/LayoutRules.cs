using Mono.Cecil;

namespace Rsre.Layouts;

/// <summary>One serialized field. <c>Tree</c> = the element's type-tree type name; <c>Seq</c> = array/list; <c>Decl</c> = declaring base class when not the owner.</summary>
internal sealed record LayoutField(string Name, string Kind, string Type, string Tree, string? Seq, string? Attr, string? Decl);

internal sealed record EnumLayout(string Underlying, bool Flags, SortedDictionary<string, long> Values);

/// <summary>Unity's serializer rules over Cecil types: which fields are serialized, in which order, as what. README.md § layouts.</summary>
internal sealed class LayoutRules
{
    // tree names as script fields get them: a managed bool is UInt8, not the engine's own "bool"
    private static readonly Dictionary<string, string> Primitives = new()
    {
        ["System.Boolean"] = "UInt8",["System.Byte"] = "UInt8", ["System.SByte"] = "SInt8", ["System.Int16"] = "SInt16",
        ["System.UInt16"] = "UInt16", ["System.Int32"] = "int", ["System.UInt32"] = "unsigned int", ["System.Int64"] = "SInt64",
        ["System.UInt64"] = "UInt64", ["System.Single"] = "float", ["System.Double"] = "double", ["System.Char"] = "UInt16",
        ["System.String"] = "string",
    };

    /// <summary>Unity types the native serializer writes itself, whatever their managed fields say.</summary>
    private static readonly Dictionary<string, string> Builtins = new()
    {
        ["UnityEngine.Vector2"] = "Vector2f", ["UnityEngine.Vector3"] = "Vector3f", ["UnityEngine.Vector4"] = "Vector4f",
        ["UnityEngine.Quaternion"] = "Quaternionf", ["UnityEngine.Color"] = "ColorRGBA", ["UnityEngine.Color32"] = "ColorRGBA",
        ["UnityEngine.Rect"] = "Rectf", ["UnityEngine.RectInt"] = "RectInt", ["UnityEngine.Bounds"] = "AABB",
        ["UnityEngine.BoundsInt"] = "BoundsInt", ["UnityEngine.Matrix4x4"] = "Matrix4x4f", ["UnityEngine.Vector2Int"] = "int2_storage",
        ["UnityEngine.Vector3Int"] = "int3_storage", ["UnityEngine.LayerMask"] = "BitField", ["UnityEngine.AnimationCurve"] = "AnimationCurve",
        ["UnityEngine.Gradient"] = "Gradient", ["UnityEngine.RectOffset"] = "RectOffset", ["UnityEngine.GUIStyle"] = "GUIStyle",
        ["UnityEngine.Hash128"] = "Hash128",
    };

    public SortedDictionary<string, List<LayoutField>> Types { get; } = new(StringComparer.Ordinal);
    public SortedDictionary<string, EnumLayout> Enums { get; } = new(StringComparer.Ordinal);

    public static bool Derives(TypeDefinition? type, params string[] roots)
    {
        for (var t = type; t is not null; t = TryResolve(t.BaseType))
            if (roots.Contains(t.FullName)) return true;
        return false;
    }

    public static bool IsScript(TypeDefinition? t) => Derives(t, "UnityEngine.MonoBehaviour", "UnityEngine.ScriptableObject");

    /// <summary>Full names from the type up to (not including) MonoBehaviour / ScriptableObject / Object.</summary>
    public static List<string> Bases(TypeDefinition type) => Chain(type).Skip(1).Select(c => c.Def.FullName).ToList();

    /// <summary>Serialized fields of <paramref name="type"/>: base classes first, each in declaration order.</summary>
    public List<LayoutField> FieldsOf(TypeReference type)
    {
        var chain = Chain(type);
        var fields = new List<LayoutField>();
        foreach (var (def, args) in Enumerable.Reverse(chain))
        foreach (var f in def.Fields)
        {
            if (f.IsStatic || f.IsLiteral || f.IsInitOnly || f.IsNotSerialized) continue;
            var reference = Has(f, "UnityEngine.SerializeReference");
            var attr = reference ? "SerializeReference" : Has(f, "UnityEngine.SerializeField") ? "SerializeField" : null;
            if (!f.IsPublic && attr is null) continue;
            if (Classify(Subst(f.FieldType, args), reference) is not { } c) continue;
            fields.Add(new LayoutField(f.Name, c.Kind, c.Type, c.Tree, c.Seq, attr, def == chain[0].Def ? null : def.FullName));
        }
        return fields;
    }

    private (string Kind, string Type, string Tree, string? Seq)? Classify(TypeReference t, bool reference)
    {
        string? seq = null;
        if (t is ArrayType a)
        {
            if (a.Rank != 1) return null;
            (seq, t) = ("array", a.ElementType);
        }
        else if (t is GenericInstanceType { ElementType.FullName: "System.Collections.Generic.List`1" } list)
        {
            (seq, t) = ("list", list.GenericArguments[0]);
        }
        if (reference) return ("ref", t.FullName, seq is null ? "managedReference" : "managedRefArrayItem", seq);
        if (t is ArrayType or GenericParameter || t.FullName.StartsWith("System.Collections.Generic.List`1", StringComparison.Ordinal)) return null;
        if (Primitives.TryGetValue(t.FullName, out var prim)) return ("prim", t.FullName, prim, seq);
        if (Builtins.TryGetValue(t.FullName, out var builtin)) return ("builtin", t.FullName, builtin, seq);
        if (TryResolve(t) is not { } def) return null;
        if (def.IsEnum)
        {
            var underlying = def.Fields.First(f => !f.IsStatic).FieldType.FullName;
            Enums.TryAdd(def.FullName, new EnumLayout(underlying, Has(def, "System.FlagsAttribute"), EnumValues(def)));
            return ("enum", def.FullName, Primitives[underlying], seq);
        }
        if (Derives(def, "UnityEngine.Object")) return ("pptr", def.FullName, $"PPtr<${def.Name}>", seq);
        if (!InlineSerializable(def)) return null;
        // registered before its fields are walked: a type that holds itself (through a list) must not recurse
        if (Types.TryAdd(t.FullName, new List<LayoutField>())) Types[t.FullName] = FieldsOf(t);
        return ("struct", t.FullName, def.Name, seq);
    }

    private static bool InlineSerializable(TypeDefinition def)
    {
        if (!def.IsSerializable || def.IsInterface || def.IsAbstract || Derives(def, "System.Delegate")) return false;
        var asm = def.Module.Assembly.Name.Name;
        return asm is not ("mscorlib" or "netstandard" or "System") && !asm.StartsWith("System.", StringComparison.Ordinal);
    }

    private static List<(TypeDefinition Def, IList<TypeReference>? Args)> Chain(TypeReference type)
    {
        var chain = new List<(TypeDefinition, IList<TypeReference>?)>();
        for (var cur = type; cur is not null;)
        {
            var args = (cur as GenericInstanceType)?.GenericArguments;
            if (TryResolve(cur) is not { } def) break;
            if (def.FullName is "UnityEngine.MonoBehaviour" or "UnityEngine.ScriptableObject" or "UnityEngine.Object" or "System.Object" or "System.ValueType") break;
            chain.Add((def, args));
            cur = def.BaseType is null ? null : Subst(def.BaseType, args);
        }
        return chain;
    }

    /// <summary>Replaces a declaring type's generic parameters with the arguments its instantiation was given.</summary>
    private static TypeReference Subst(TypeReference t, IList<TypeReference>? args)
    {
        if (args is null) return t;
        switch (t)
        {
            case GenericParameter { Type: GenericParameterType.Type } p when p.Position < args.Count:
                return args[p.Position];
            case ArrayType a:
                return new ArrayType(Subst(a.ElementType, args), a.Rank);
            case GenericInstanceType g:
                var inst = new GenericInstanceType(g.ElementType);
                foreach (var x in g.GenericArguments) inst.GenericArguments.Add(Subst(x, args));
                return inst;
            default:
                return t;
        }
    }

    private static SortedDictionary<string, long> EnumValues(TypeDefinition def)
    {
        var values = new SortedDictionary<string, long>(StringComparer.Ordinal);
        foreach (var f in def.Fields.Where(f => f.IsLiteral && f.Constant is not null))
            values[f.Name] = f.Constant is ulong u ? unchecked((long)u) : Convert.ToInt64(f.Constant);
        return values;
    }

    private static bool Has(ICustomAttributeProvider p, string attribute) =>
        p.HasCustomAttributes && p.CustomAttributes.Any(a => a.AttributeType.FullName == attribute);

    private static TypeDefinition? TryResolve(TypeReference? r)
    {
        if (r is null) return null;
        try { return r.Resolve(); }
        catch (AssemblyResolutionException) { return null; }
    }
}

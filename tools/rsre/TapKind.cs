using Mono.Cecil;

namespace Rsre;

/// <summary>What the probe tap before encoding 3 wrote for a value of a type (tools/tap ProbeValue.Append then): <c>ok</c>;
/// <c>lost</c>, always null; <c>maybe</c>, an interface or base class, so null for some runtime types; <c>entity</c>, null for a
/// killed one or a prefab; <c>transform</c>, null without a collider. A collection is its items' kind with <c>items-</c> before it.</summary>
internal static class TapKind
{
    private const int Deep = 6;

    private static readonly HashSet<string> Exact =
    [
        "System.String", "UnityEngine.Vector3", "UnityEngine.Quaternion", "UnityEngine.Vector2", "BaseEntity/RPCMessage", "ConsoleSystem/Arg",
        "HitInfo", "BaseNetworkable/SaveInfo", "Rust.Ai.AStarNode", "Rust.Ai.Gen2.SenseComponent/VisibilityStatus",
    ];

    private static readonly string[] Derived = ["IAIPathNode", "AIPoint", "AIInformationZone", "TrainTrackSpline", "AIMovePointPath", "UnityEngine.Collider"];

    private static readonly HashSet<string> Roots =
    [
        "System.Object", "UnityEngine.Object", "UnityEngine.Component", "UnityEngine.Behaviour", "UnityEngine.MonoBehaviour",
        "BaseMonoBehaviour", "FacepunchBehaviour", "System.ValueType",
    ];

    public static bool Lost(TypeReference t) => Of(t, 0) is "lost" or "items-lost";

    internal static string Of(TypeReference t, int deep)
    {
        if (deep > Deep || t is GenericParameter) return "maybe";
        if (t is ByReferenceType r) return Of(r.ElementType, deep);
        if (t is ArrayType a) return Items(a.ElementType, deep);
        if (t.IsPrimitive || Exact.Contains(t.FullName)) return "ok";
        var g = t as GenericInstanceType;
        if (g?.ElementType.FullName == "System.Nullable`1") return Of(g.GenericArguments[0], deep);
        var supers = Supers(t).ToHashSet(StringComparer.Ordinal);
        if (supers.Contains("BaseNetworkable")) return "entity";
        if (Derived.Any(supers.Contains)) return "ok";
        if (supers.Contains("UnityEngine.Transform")) return "transform";
        var d = Def(t);
        if (d?.IsEnum == true) return "ok";
        if (supers.Contains("System.Collections.IEnumerable")) return g is null ? "maybe" : Items(g.GenericArguments[^1], deep);
        if (t.IsValueType || d?.IsValueType == true)
        {
            var fields = d?.Fields.Where(f => !f.IsStatic).ToArray();
            return fields is { Length: 1 } && fields[0].FieldType.IsPrimitive ? "ok" : "lost";
        }
        return d is null || d.IsInterface || Roots.Contains(t.FullName) ? "maybe" : "lost";
    }

    private static string Items(TypeReference item, int deep)
    {
        var k = Of(item, deep + 1);
        return k == "ok" ? k : "items-" + k.Replace("items-", "");
    }

    internal static TypeDefinition? Def(TypeReference? t)
    {
        if (t is null or GenericParameter) return null;
        try { return t.Resolve(); }
        catch (AssemblyResolutionException) { return null; }
    }

    private static IEnumerable<string> Supers(TypeReference? t)
    {
        while (t is not null)
        {
            yield return t.GetElementType().FullName;
            if (Def(t) is not { } d) yield break;
            foreach (var i in d.Interfaces) yield return i.InterfaceType.GetElementType().FullName;
            t = d.BaseType;
        }
    }
}

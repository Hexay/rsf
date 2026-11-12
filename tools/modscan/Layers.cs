using Microsoft.CodeAnalysis;

namespace Modscan;

/// Metadata references (server Managed/ + Oxide DLLs) and symbol → layer/key mapping.
public static class Layers
{
    public static List<MetadataReference> LoadReferences(string managedDir, string oxideDir)
    {
        var oxide = Directory.GetFiles(oxideDir, "*.dll");
        var oxideNames = oxide.Select(Path.GetFileName).ToHashSet(StringComparer.OrdinalIgnoreCase);
        // The vanilla install wins for game assemblies; Oxide's zip only contributes Oxide.* and anything missing.
        // Oxide.References re-bundles Newtonsoft.Json (CS0433 against the server's copy), so the server's copy goes.
        return Directory.GetFiles(managedDir, "*.dll")
            .Where(p => Path.GetFileName(p) != "Newtonsoft.Json.dll" || !oxideNames.Contains("Oxide.References.dll"))
            .Concat(oxide.Where(p => !File.Exists(Path.Combine(managedDir, Path.GetFileName(p)))))
            .Where(IsManaged)
            .Select(p => (MetadataReference)MetadataReference.CreateFromFile(p))
            .ToList();
    }

    static bool IsManaged(string path)
    {
        try { using var _ = Mono.Cecil.AssemblyDefinition.ReadAssembly(path); return true; }
        catch (BadImageFormatException) { return false; }
    }

    public static Layer Classify(string assembly) => assembly switch
    {
        "Oxide.References" => Layer.Lib,
        _ when assembly.StartsWith("Oxide.") => Layer.Oxide,
        "Assembly-CSharp" or "Assembly-CSharp-firstpass" => Layer.Game,
        _ when assembly.StartsWith("Facepunch.") || assembly.StartsWith("Rust.") => Layer.Game,
        _ when assembly.StartsWith("UnityEngine") || assembly.StartsWith("Unity.") => Layer.Unity,
        "mscorlib" or "netstandard" or "System" => Layer.Bcl,
        _ when assembly.StartsWith("System.") || assembly.StartsWith("Mono.") || assembly.StartsWith("Microsoft.") => Layer.Bcl,
        _ => Layer.Lib,
    };

    static readonly SymbolDisplayFormat TypeFmt = new(
        typeQualificationStyle: SymbolDisplayTypeQualificationStyle.NameAndContainingTypesAndNamespaces,
        genericsOptions: SymbolDisplayGenericsOptions.None);

    /// Normalises a bound symbol to the definition worth counting; null for locals, namespaces, etc.
    public static ISymbol? Normalize(ISymbol? s)
    {
        if (s is IMethodSymbol { ReducedFrom: { } red }) s = red;
        s = s?.OriginalDefinition;
        while (s is IArrayTypeSymbol arr) s = arr.ElementType.OriginalDefinition;
        if (s is IPointerTypeSymbol ptr) s = ptr.PointedAtType.OriginalDefinition;
        if (s is IMethodSymbol { MethodKind: MethodKind.LocalFunction or MethodKind.AnonymousFunction }) return null;
        return s switch
        {
            INamedTypeSymbol { IsTupleType: false, TypeKind: not TypeKind.Error } => s,
            IMethodSymbol or IFieldSymbol or IPropertySymbol or IEventSymbol when s.ContainingType != null => s,
            _ => null,
        };
    }

    public static IAssemblySymbol? AssemblyOf(ISymbol s) =>
        s is INamedTypeSymbol t ? t.ContainingAssembly : s.ContainingType?.ContainingAssembly;

    public static string TypeKey(ITypeSymbol t) => t.OriginalDefinition.ToDisplayString(TypeFmt);

    public static string Key(ISymbol s) => s switch
    {
        INamedTypeSymbol t => TypeKey(t),
        IMethodSymbol { MethodKind: MethodKind.Constructor or MethodKind.StaticConstructor } m => $"{TypeKey(m.ContainingType)}::.ctor",
        IMethodSymbol { AssociatedSymbol: IPropertySymbol or IEventSymbol } m => Key(m.AssociatedSymbol!),
        IPropertySymbol { IsIndexer: true } p => $"{TypeKey(p.ContainingType)}::this[]",
        _ => $"{TypeKey(s.ContainingType)}::{s.Name}",
    };

    public static string KindOf(ISymbol s) => s switch
    {
        INamedTypeSymbol => "type",
        IMethodSymbol { MethodKind: MethodKind.Constructor } => "ctor",
        IMethodSymbol => "method",
        IFieldSymbol { ContainingType.TypeKind: TypeKind.Enum } => "enum",
        IFieldSymbol { IsConst: true } => "const",
        IFieldSymbol => "field",
        IPropertySymbol => "property",
        IEventSymbol => "event",
        _ => "other",
    };

    /// Declaring type key of a member key ("A.B::m" → "A.B"); types map to themselves.
    public static string TypeOfKey(string key)
    {
        int i = key.IndexOf("::", StringComparison.Ordinal);
        return i < 0 ? key : key[..i];
    }
}

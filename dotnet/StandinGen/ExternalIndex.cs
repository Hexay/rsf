using Mono.Cecil;

namespace StandinGen;

/// The real assemblies the stand-in compiles against: the running runtime's framework plus Newtonsoft.Json.
/// A game-side reference whose full name is public here maps to the real type instead of being mirrored.
sealed class ExternalIndex
{
    readonly Dictionary<string, TypeDefinition> types = new(StringComparer.Ordinal);
    public readonly List<string> ReferencePaths = [];
    public string NewtonsoftPath = "";

    public static ExternalIndex Load()
    {
        var x = new ExternalIndex();
        var fx = RefPack() ?? Path.GetDirectoryName(typeof(object).Assembly.Location)!;
        if (!fx.Contains("microsoft.netcore.app.ref"))
            Console.Error.WriteLine($"warning: no net9.0 reference pack found; compiling against the runtime ({fx}) ties consumers to it");
        foreach (var p in Directory.GetFiles(fx, "*.dll").Order(StringComparer.Ordinal))
            if (TryRead(p) is { } m) { x.ReferencePaths.Add(p); AddPublic(m.Types, x.types); }
        x.NewtonsoftPath = typeof(Newtonsoft.Json.JsonConvert).Assembly.Location;
        AddPublic(TryRead(x.NewtonsoftPath)!.Types, x.types);
        x.ReferencePaths.Add(x.NewtonsoftPath);
        return x;
    }

    /// Highest 9.0.x net9.0 reference pack in the NuGet cache; consumers built for net9.0 must not see CoreLib 10.
    static string? RefPack()
    {
        var root = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.UserProfile), ".nuget/packages/microsoft.netcore.app.ref");
        if (!Directory.Exists(root)) return null;
        return Directory.GetDirectories(root)
            .Select(d => (Dir: Path.Combine(d, "ref/net9.0"), Ver: Version.TryParse(Path.GetFileName(d), out var v) ? v : null))
            .Where(t => t.Ver is { Major: 9 } && Directory.Exists(t.Dir))
            .OrderByDescending(t => t.Ver).Select(t => t.Dir).FirstOrDefault();
    }

    public bool Has(string key) => types.ContainsKey(key);

    public TypeDefinition? Find(string key) => types.GetValueOrDefault(key);

    static ModuleDefinition? TryRead(string path)
    {
        try { return ModuleDefinition.ReadModule(path, new ReaderParameters { ReadingMode = ReadingMode.Deferred }); }
        catch (BadImageFormatException) { return null; }
    }

    static void AddPublic(IEnumerable<TypeDefinition> list, Dictionary<string, TypeDefinition> into)
    {
        foreach (var t in list)
        {
            if (!(t.IsPublic || t.IsNestedPublic)) continue;
            into.TryAdd(t.FullName, t);
            if (t.HasNestedTypes) AddPublic(t.NestedTypes, into);
        }
    }

    /// ` : base(...)` for a class whose base is an external type: its parameterless ctor, else the shortest
    /// accessible one called with `default` arguments; null when none is callable.
    public string? BaseCall(TypeReference baseRef, TypeNames tn)
    {
        var g = baseRef as GenericInstanceType;
        if (Find((g?.ElementType ?? baseRef).FullName) is not { } x) return null;
        var ctors = x.Methods
            .Where(m => m.IsConstructor && !m.IsStatic && (m.IsPublic || m.IsFamily || m.IsFamilyOrAssembly))
            .OrderBy(m => m.Parameters.Count).ToList();
        if (ctors.Any(c => c.Parameters.Count == 0)) return " : base()";
        var sub = new TypeNames(_ => true)
        {
            Subst = gp => g != null && gp.Type == GenericParameterType.Type && gp.Position < g.GenericArguments.Count
                ? tn.Render(g.GenericArguments[gp.Position]) : null,
        };
        foreach (var c in ctors)
        {
            var args = c.Parameters.Select(p => p.ParameterType is ByReferenceType or PointerType ? null : sub.Render(p.ParameterType)).ToList();
            if (args.All(a => a != null)) return $" : base({string.Join(", ", args.Select(a => $"default({a})"))})";
        }
        return null;
    }
}

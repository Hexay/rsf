using Mono.Cecil;

namespace Rsre;

/// <summary>A build's assemblies open in Cecil, with index keys and lambda→owner attribution for xref.</summary>
internal sealed class LoadedBuild : IDisposable
{
    private const int SampleEvery = 997;

    private readonly List<(ModuleDefinition Module, string Assembly)> _modules;
    private readonly Dictionary<(string, int), string> _keys;
    private readonly Dictionary<MethodDefinition, MethodDefinition> _owner = new();

    private LoadedBuild(List<(ModuleDefinition, string)> modules, Dictionary<(string, int), string> keys)
    {
        _modules = modules;
        _keys = keys;
        foreach (var m in Methods.Where(m => !IlHasher.IsGenerated(m))) ClaimFolds(m, m);
    }

    /// <summary>Opens the index's own DLLs and checks a sample of tokens still map to the indexed keys.</summary>
    public static LoadedBuild Open(BuildIndex index)
    {
        var resolver = new DefaultAssemblyResolver();
        resolver.AddSearchDirectory(index.ManagedDir);
        var modules = index.Assemblies
            .Select(a => (ModuleDefinition.ReadModule(Path.Combine(index.ManagedDir, a + ".dll"), new ReaderParameters { AssemblyResolver = resolver }), a))
            .ToList();
        var keys = index.Methods.ToDictionary(m => (m.Assembly, m.Token), m => m.Key);
        var build = new LoadedBuild(modules, keys);
        build.CheckMatches(index);
        return build;
    }

    public static LoadedBuild FromModules(IEnumerable<ModuleDefinition> modules) =>
        new(modules.Select(m => (m, m.Assembly.Name.Name)).ToList(), new Dictionary<(string, int), string>());

    public IEnumerable<TypeDefinition> Types => _modules.SelectMany(m => m.Module.GetTypes());

    public IEnumerable<MethodDefinition> Methods => Types.SelectMany(t => t.Methods);

    /// <summary>The index key for a method of this build; any other method gets the same key format.</summary>
    public string KeyOf(MethodDefinition m) =>
        _keys.TryGetValue((AssemblyOf(m), m.MetadataToken.ToInt32()), out var key) ? key : MethodIndexer.Key(m);

    public string KeyOf(MethodReference r)
    {
        var def = TryResolve(r);
        if (def is not null) return KeyOf(def);
        var e = r.GetElementMethod();
        return IlHasher.Normalize($"{e.DeclaringType.FullName}::{e.Name}({string.Join(",", e.Parameters.Select(p => p.ParameterType.FullName))})");
    }

    /// <summary>The non-generated method a lambda / local function / state machine body belongs to (itself otherwise).</summary>
    public MethodDefinition OwnerOf(MethodDefinition m) => _owner.GetValueOrDefault(m, m);

    /// <summary>A method plus every generated body folded into it, as IlHasher does.</summary>
    public IEnumerable<MethodDefinition> WithFolds(MethodDefinition m) =>
        new[] { m }.Concat((_folds ??= _owner.ToLookup(kv => kv.Value, kv => kv.Key))[m]);

    private ILookup<MethodDefinition, MethodDefinition>? _folds;

    public static MethodDefinition? TryResolve(MethodReference r)
    {
        try { return r.Resolve(); }
        catch (AssemblyResolutionException) { return null; }
    }

    public static FieldDefinition? TryResolve(FieldReference r)
    {
        try { return r.Resolve(); }
        catch (AssemblyResolutionException) { return null; }
    }

    private string AssemblyOf(MethodDefinition m)
    {
        foreach (var (module, asm) in _modules) if (module == m.Module) return asm;
        return m.Module.Assembly.Name.Name;
    }

    private void ClaimFolds(MethodDefinition owner, MethodDefinition from)
    {
        foreach (var fold in IlHasher.FoldedInto(from))
        {
            if (fold == owner || !_owner.TryAdd(fold, owner)) continue;
            ClaimFolds(owner, fold);
        }
    }

    // A live install (C:\steamcmd) moves on with updates; xref over different DLLs would print wrong keys.
    private void CheckMatches(BuildIndex index)
    {
        var byAsm = _modules.ToDictionary(m => m.Assembly, m => m.Module);
        for (var i = 0; i < index.Methods.Count; i += SampleEvery)
        {
            var e = index.Methods[i];
            var def = byAsm[e.Assembly].LookupToken(e.Token) as MethodDefinition;
            if (def is null || IlHasher.Hash(def) != e.Hash)
                throw new InvalidOperationException($"{index.ManagedDir} no longer holds build {index.Build} ({e.Key} differs); re-snapshot or point the index at an archive");
        }
    }

    public void Dispose()
    {
        foreach (var (module, _) in _modules) module.Dispose();
    }
}

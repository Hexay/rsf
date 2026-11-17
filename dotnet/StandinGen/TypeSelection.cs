using Mono.Cecil;

namespace StandinGen;

enum Bucket { Emit, External, Unmapped }

/// Which managed types become stand-in types: every type of the included game assemblies, plus the closure of
/// types they reference (closure types contribute only their structure; their members are emitted when they resolve).
sealed class TypeSelection
{
    public static readonly string[] ExcludedAssemblies = ["Rust.RenderPipeline.Tests", "Rust.UI.Toolkit.DemoControls", "Rust.UI.Toolkit.Examples"];

    /// Engine assemblies whose public API is rooted too: plugins call Time/Mathf/Debug/Physics etc. from bodies,
    /// which no game signature references.
    public static readonly string[] RootAssemblies =
        ["UnityEngine.CoreModule", "UnityEngine.PhysicsModule", "UnityEngine.UI", "UnityEngine.TextRenderingModule", "BoomlagoonJSON",
         "UnityEngine.UnityWebRequestModule", "UnityEngine.AIModule", "UnityEngine.ImageConversionModule"];

    public readonly ExternalIndex Ext;
    public readonly Dictionary<string, TypeDefinition> Defs = new(StringComparer.Ordinal);
    public readonly List<string> Duplicates = [];
    public readonly HashSet<string> Emit = new(StringComparer.Ordinal);
    public readonly List<TypeDefinition> Order = [];
    readonly Dictionary<string, Bucket> buckets = new(StringComparer.Ordinal);

    TypeSelection(ExternalIndex ext) => Ext = ext;

    public static string Asm(TypeDefinition d) => d.Module.Assembly.Name.Name;

    public static bool IsIncluded(string asm) =>
        asm is "Assembly-CSharp" or "Assembly-CSharp-firstpass"
        || (asm.StartsWith("Facepunch.") || asm.StartsWith("Rust.")) && !ExcludedAssemblies.Contains(asm);

    static bool IsBclLike(string asm) =>
        asm is "mscorlib" or "netstandard" or "System" or "Newtonsoft.Json"
        || asm.StartsWith("System.") || asm.StartsWith("Microsoft.");

    static int Rank(string asm) => asm == "Assembly-CSharp" ? 0 : asm == "Assembly-CSharp-firstpass" ? 1 : IsIncluded(asm) ? 2 : 3;

    public static TypeSelection Load(string managed, ExternalIndex ext)
    {
        var sel = new TypeSelection(ext);
        var resolver = new Resolver();
        var rp = new ReaderParameters { AssemblyResolver = resolver, ReadingMode = ReadingMode.Deferred };
        var mods = new List<ModuleDefinition>();
        foreach (var p in Directory.GetFiles(managed, "*.dll"))
            try { mods.Add(ModuleDefinition.ReadModule(p, rp)); } catch (BadImageFormatException) { }
        foreach (var m in mods) resolver.Add(m.Assembly);
        foreach (var m in mods.OrderBy(m => Rank(m.Assembly.Name.Name)).ThenBy(m => m.Assembly.Name.Name, StringComparer.Ordinal))
            foreach (var t in All(m.Types))
                if (!sel.Defs.TryAdd(t.FullName, t) && sel.Classify(t.FullName) == Bucket.Emit)
                    sel.Duplicates.Add($"{t.FullName}\tin {m.Assembly.Name.Name}\tkept {Asm(sel.Defs[t.FullName])}");
        sel.Close();
        return sel;
    }

    static IEnumerable<TypeDefinition> All(IEnumerable<TypeDefinition> types)
    {
        foreach (var t in types)
        {
            yield return t;
            if (t.HasNestedTypes) foreach (var n in All(t.NestedTypes)) yield return n;
        }
    }

    public Bucket Classify(string key)
    {
        if (buckets.TryGetValue(key, out var b)) return b;
        b = Ext.Has(key) ? Bucket.External
            : !Defs.TryGetValue(key, out var d) || IsBclLike(Asm(d)) || IsGenerated(d) || !IsNameable(d) ? Bucket.Unmapped
            : Bucket.Emit;
        return buckets[key] = b;
    }

    static bool IsGenerated(TypeDefinition d)
    {
        for (var t = d; t != null; t = t.DeclaringType)
            if (t.Name.Contains('<') || t.Name.Contains('>') || Meta.HasAttr(t, "CompilerGeneratedAttribute") || Meta.HasAttr(t, "EmbeddedAttribute"))
                return true;
        return false;
    }

    static bool IsNameable(TypeDefinition d)
    {
        for (var t = d; t != null; t = t.DeclaringType)
        {
            if (!Meta.IsIdent(Meta.StripArity(t.Name))) return false;
            if (t.DeclaringType == null && t.Namespace.Length > 0 && !t.Namespace.Split('.').All(Meta.IsIdent)) return false;
        }
        return true;
    }

    /// The definition a reference names, preferring the real external one (its semantics are what we compile against).
    public TypeDefinition? Resolve(TypeReference t)
    {
        var key = (t is GenericInstanceType g ? g.ElementType : t).FullName;
        return Ext.Find(key) ?? Defs.GetValueOrDefault(key);
    }

    public bool IsUnityObject(TypeDefinition d)
    {
        for (TypeDefinition? t = d; t != null; t = t.BaseType is { } b ? Resolve(b) : null)
            if (t.FullName == "UnityEngine.Object") return true;
        return false;
    }

    /// Plain data types of the game run their decompiled vanilla bodies; UnityEngine.Object types (ECS-backed) throw.
    public bool RunsVanilla(TypeDefinition d) => IsIncluded(Asm(d)) && !d.IsInterface && !IsUnityObject(d);

    /// Engine value types and static classes (Color, Vector4, Quaternion, Assert…): members whose IL Purity
    /// accepts run vanilla; externs (no IL) throw unless an impl displaces them.
    /// Attributes of any external assembly too (JetBrains' UsedImplicitly on a plugin method).
    public static bool IsEngineManaged(TypeDefinition d) =>
        Asm(d) == "UnityEngine.CoreModule" && (d.IsValueType && !d.IsEnum || d.IsAbstract && d.IsSealed)
        || d.BaseType?.FullName == "System.Attribute" || ServedQueries.Contains(d.FullName);

    /// Query types whose externs Impl/Physics.cs serves from the server: their vanilla overloads run on top.
    static readonly HashSet<string> ServedQueries =
        ["UnityEngine.Physics", "UnityEngine.PhysicsScene", "UnityEngine.RaycastHit", "UnityEngine.AI.NavMesh", "UnityEngine.AI.NavMeshHit"];

    /// Oxide's Publicizer skips assemblies named `Unity*`: their protected members stay protected for plugins
    /// (SignArtist's `protected override DownloadHandlerScript.ReceiveData`).
    /// Only pure `protected`: `protected internal`/`internal` stay public, as overrides across them must agree.
    public static bool KeepsProtected(MethodDefinition m) =>
        m.IsFamily && Asm(m.DeclaringType).StartsWith("Unity", StringComparison.OrdinalIgnoreCase);

    /// True when a virtual of this name/arity first comes from an external base, or is a kept protected one of
    /// a `Unity*` base (its access must then be kept).
    public bool OverridesExternal(MethodDefinition m)
    {
        var b = m.DeclaringType.BaseType;
        while (b != null && Resolve(b) is { } d)
        {
            var same = d.Methods.Where(x => x.Name == m.Name && x.IsVirtual && x.Parameters.Count == m.Parameters.Count);
            if (Ext.Has(d.FullName) ? same.Any() : same.Any(KeepsProtected))
                return true;
            b = d.BaseType;
        }
        return false;
    }

    void Close()
    {
        var queue = new Queue<TypeDefinition>();
        void Visit(TypeReference? r)
        {
            foreach (var key in Leaves(r))
                if (Classify(key) == Bucket.Emit && Emit.Add(key)) { Order.Add(Defs[key]); queue.Enqueue(Defs[key]); }
        }
        void VisitEnums(TypeReference? r)
        {
            foreach (var key in Leaves(r))
                if (Classify(key) == Bucket.Emit && Defs[key].IsEnum && Emit.Add(key)) { Order.Add(Defs[key]); queue.Enqueue(Defs[key]); }
        }
        foreach (var d in Defs.Values.ToList())
            if ((IsIncluded(Asm(d)) || RootAssemblies.Contains(Asm(d)) && IsPublicApi(d))
                && Classify(d.FullName) == Bucket.Emit && Emit.Add(d.FullName)) { Order.Add(d); queue.Enqueue(d); }
        while (queue.Count > 0)
        {
            var d = queue.Dequeue();
            foreach (var r in Structural(d)) Visit(r);
            if (IsIncluded(Asm(d))) foreach (var r in MemberRefs(d)) Visit(r);
            else foreach (var r in MemberRefs(d)) VisitEnums(r);
        }
    }

    static bool IsPublicApi(TypeDefinition d) => d.DeclaringType == null ? d.IsPublic : d.IsNestedPublic && IsPublicApi(d.DeclaringType);

    public static IEnumerable<string> Leaves(TypeReference? t)
    {
        switch (t)
        {
            case null or GenericParameter or FunctionPointerType: yield break;
            case GenericInstanceType g:
                foreach (var k in Leaves(g.ElementType)) yield return k;
                foreach (var a in g.GenericArguments) foreach (var k in Leaves(a)) yield return k;
                yield break;
            case TypeSpecification s:
                foreach (var k in Leaves(s.ElementType)) yield return k;
                yield break;
            default: yield return t.FullName; yield break;
        }
    }

    static IEnumerable<TypeReference?> Structural(TypeDefinition d)
    {
        yield return d.DeclaringType;
        yield return d.BaseType;
        foreach (var i in d.Interfaces) yield return i.InterfaceType;
        foreach (var gp in d.GenericParameters) foreach (var c in gp.Constraints) yield return c.ConstraintType;
        if (Meta.KindOf(d) == "delegate" && d.Methods.FirstOrDefault(m => m.Name == "Invoke") is { } inv)
            foreach (var r in Signature(inv)) yield return r;
    }

    static IEnumerable<TypeReference?> Signature(MethodDefinition m)
    {
        yield return m.ReturnType;
        foreach (var p in m.Parameters) yield return p.ParameterType;
        foreach (var gp in m.GenericParameters) foreach (var c in gp.Constraints) yield return c.ConstraintType;
        foreach (var o in m.Overrides) yield return o.DeclaringType;
    }

    static IEnumerable<TypeReference?> MemberRefs(TypeDefinition d)
    {
        foreach (var f in d.Fields) if (!f.Name.Contains('<')) yield return f.FieldType;
        foreach (var p in d.Properties)
        {
            yield return p.PropertyType;
            foreach (var x in p.Parameters) yield return x.ParameterType;
        }
        foreach (var e in d.Events) yield return e.EventType;
        foreach (var m in d.Methods)
            if (!m.Name.StartsWith('<')) foreach (var r in Signature(m)) yield return r;
    }

    sealed class Resolver : IAssemblyResolver
    {
        readonly Dictionary<string, AssemblyDefinition> byName = new(StringComparer.OrdinalIgnoreCase);
        public void Add(AssemblyDefinition a) => byName.TryAdd(a.Name.Name, a);
        public AssemblyDefinition? Resolve(AssemblyNameReference name) => byName.GetValueOrDefault(name.Name);
        public AssemblyDefinition? Resolve(AssemblyNameReference name, ReaderParameters parameters) => Resolve(name);
        public void Dispose() { }
    }
}

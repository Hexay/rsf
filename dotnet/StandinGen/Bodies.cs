using System.Collections.Concurrent;
using System.Reflection.Metadata.Ecma335;
using ICSharpCode.Decompiler;
using ICSharpCode.Decompiler.CSharp;
using ICSharpCode.Decompiler.CSharp.OutputVisitor;
using ICSharpCode.Decompiler.CSharp.Syntax;
using ICSharpCode.Decompiler.TypeSystem;
using Mono.Cecil;

namespace StandinGen;

/// Vanilla member bodies and field initializers, decompiled (ICSharpCode.Decompiler) into fully qualified C#.
/// Keyed by assembly + metadata token, so Cecil members look theirs up directly. Output stays in out/standin.
sealed class Bodies
{
    readonly ConcurrentDictionary<string, string> inits = new(StringComparer.Ordinal);
    readonly ConcurrentDictionary<string, string> bodies = new(StringComparer.Ordinal);
    readonly ConcurrentDictionary<string, string> ctorInits = new(StringComparer.Ordinal);
    public int Failed;

    static string Key(string asm, int token) => asm + ":" + token.ToString("X8");

    static string Key(IMemberDefinition m) => Key(((MemberReference)m).Module.Assembly.Name.Name, m.MetadataToken.ToInt32());

    public string? FieldInit(FieldDefinition f) => inits.GetValueOrDefault(Key(f));
    public string? PropertyInit(PropertyDefinition p) => inits.GetValueOrDefault(Key(p));

    /// The method's block (`{ ... }`), or null when it has none (abstract, auto accessor, removed default ctor).
    public string? Body(MethodDefinition m) => bodies.GetValueOrDefault(Key(m));

    /// ` : base(...)` / ` : this(...)`, or "" when the ctor has none.
    public string CtorInit(MethodDefinition m) => ctorInits.GetValueOrDefault(Key(m)) ?? "";

    static DecompilerSettings Settings() => new(ICSharpCode.Decompiler.CSharp.LanguageVersion.CSharp12_0)
    {
        ThrowOnAssemblyResolveErrors = false,
        UsingDeclarations = false,
        UseExpressionBodyForCalculatedGetterOnlyProperties = false,
        LoadInMemory = true,
    };

    /// Load's result from `cacheDir` (BodyCache) when there, else Load's and stores it; whether it was a hit.
    public static (Bodies, bool) LoadCached(string managed, IReadOnlyDictionary<string, List<string>> typesByAsm, int threads, string cacheDir)
    {
        var path = BodyCache.PathFor(cacheDir, managed, typesByAsm);
        if (BodyCache.Read(path) is { } e)
        {
            var c = new Bodies { Failed = e.Failed };
            foreach (var (k, v) in e.Inits) c.inits[k] = v;
            foreach (var (k, v) in e.Bodies) c.bodies[k] = v;
            foreach (var (k, v) in e.CtorInits) c.ctorInits[k] = v;
            return (c, true);
        }
        var b = Load(managed, typesByAsm, threads);
        BodyCache.Write(path, new(b.Failed, new(b.inits), new(b.bodies), new(b.ctorInits)));
        return (b, false);
    }

    /// Decompiles the given top-level types (Cecil full names) of each assembly with `threads` decompilers each.
    public static Bodies Load(string managed, IReadOnlyDictionary<string, List<string>> typesByAsm, int threads)
    {
        var b = new Bodies();
        foreach (var (asm, types) in typesByAsm)
        {
            var path = Path.Combine(managed, asm + ".dll");
            var chunks = types.Select((t, i) => (t, i)).GroupBy(x => x.i % threads, x => x.t).ToList();
            Parallel.ForEach(chunks, new ParallelOptions { MaxDegreeOfParallelism = threads }, chunk =>
            {
                var dec = new CSharpDecompiler(path, Settings());
                foreach (var t in chunk)
                {
                    try { b.Collect(asm, dec.DecompileType(new FullTypeName(t))); }
                    catch (Exception) { Interlocked.Increment(ref b.Failed); }
                }
            });
        }
        return b;
    }

    void Collect(string asm, SyntaxTree tree)
    {
        foreach (var node in tree.Descendants)
        {
            switch (node)
            {
                case VariableInitializer vi when vi.Parent is FieldDeclaration fd && !vi.Initializer.IsNull:
                    if ((vi.GetSymbol() ?? fd.GetSymbol()) is IField f) inits[Token(asm, f)] = Print(vi.Initializer);
                    break;
                case PropertyDeclaration pd when !pd.Initializer.IsNull && pd.GetSymbol() is IProperty p:
                    inits[Token(asm, p)] = Print(pd.Initializer);
                    break;
                case ConstructorDeclaration cd when cd.GetSymbol() is IMethod m:
                    bodies[Token(asm, m)] = Print(cd.Body);
                    if (!cd.Initializer.IsNull) ctorInits[Token(asm, m)] = " : " + Print(cd.Initializer).TrimStart(':', ' ');
                    break;
                case MethodDeclaration or OperatorDeclaration or Accessor when node.GetSymbol() is IMethod m:
                    var body = node.GetChildByRole(Roles.Body);
                    if (!body.IsNull) bodies[Token(asm, m)] = Print(body);
                    break;
            }
        }
    }

    static string Token(string asm, IEntity e) => Key(asm, MetadataTokens.GetToken(e.MetadataToken));

    static readonly CSharpFormattingOptions Format = FormattingOptionsFactory.CreateAllman();

    static string Print(AstNode n)
    {
        var w = new StringWriter();
        n.AcceptVisitor(new CSharpOutputVisitor(w, Format));
        return w.ToString();
    }
}

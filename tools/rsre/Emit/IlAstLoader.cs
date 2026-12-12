using System.Reflection.Metadata;
using System.Reflection.Metadata.Ecma335;
using ICSharpCode.Decompiler;
using ICSharpCode.Decompiler.CSharp;
using ICSharpCode.Decompiler.IL;
using ICSharpCode.Decompiler.IL.Transforms;
using ICSharpCode.Decompiler.Metadata;
using ICSharpCode.Decompiler.TypeSystem;

namespace Rsre.Emit;

/// <summary>A build's assemblies in the decompiler's type system; methods come out as transformed ILAst (DESIGN.md § Source).</summary>
internal sealed class IlAstLoader
{
    private readonly Dictionary<string, (PEFile File, DecompilerTypeSystem Ts)> _modules = new();
    private readonly string _managedDir;
    private readonly UniversalAssemblyResolver _resolver;

    public DecompilerSettings Settings { get; } = new() { ThrowOnAssemblyResolveErrors = false };

    /// <param name="searchDirs">More dirs to resolve references from (a test assembly's BCL).</param>
    public IlAstLoader(string managedDir, string mainAssembly = "Assembly-CSharp", params string[] searchDirs)
    {
        _managedDir = managedDir;
        _resolver = new UniversalAssemblyResolver(Path.Combine(managedDir, mainAssembly + ".dll"), false, null);
        _resolver.AddSearchDirectory(managedDir);
        foreach (var d in searchDirs) _resolver.AddSearchDirectory(d);
    }

    public DecompilerTypeSystem TypeSystem(string assembly) => Module(assembly).Ts;

    private (PEFile File, DecompilerTypeSystem Ts) Module(string assembly)
    {
        if (_modules.TryGetValue(assembly, out var m)) return m;
        var file = new PEFile(Path.Combine(_managedDir, assembly + ".dll"));
        var ts = new DecompilerTypeSystem(file, _resolver, Settings);
        return _modules[assembly] = (file, ts);
    }

    public IMethod Method(string assembly, int token)
    {
        var ts = Module(assembly).Ts;
        return ts.MainModule.GetDefinition((MethodDefinitionHandle)MetadataTokens.EntityHandle(token));
    }

    /// <summary>The method's body after the decompiler's full IL transform pipeline (what C# output is printed from).</summary>
    public ILFunction Load(string assembly, int token)
    {
        var (file, ts) = Module(assembly);
        var handle = (MethodDefinitionHandle)MetadataTokens.EntityHandle(token);
        var def = file.Metadata.GetMethodDefinition(handle);
        var body = file.Reader.GetMethodBody(def.RelativeVirtualAddress);
        var method = ts.MainModule.GetDefinition(handle);
        var reader = new ILReader(ts.MainModule) { UseDebugSymbols = false };
        var function = reader.ReadIL(handle, body, new GenericContext(method.DeclaringTypeDefinition?.TypeParameters, method.TypeParameters), ILFunctionKind.TopLevelFunction, CancellationToken.None);
        var context = new ILTransformContext(function, ts, null, Settings);
        SetDecompileRun(context);
        foreach (var transform in CSharpDecompiler.GetILTransforms())
            transform.Run(function, context);
        return function;
    }

    // DecompileRun is internal; transforms (local functions, display classes) read it.
    private void SetDecompileRun(ILTransformContext context)
    {
        var prop = typeof(ILTransformContext).GetProperty("DecompileRun", System.Reflection.BindingFlags.Instance | System.Reflection.BindingFlags.NonPublic | System.Reflection.BindingFlags.Public)!;
        prop.SetValue(context, Activator.CreateInstance(prop.PropertyType, System.Reflection.BindingFlags.Instance | System.Reflection.BindingFlags.NonPublic | System.Reflection.BindingFlags.Public, null, [Settings], null));
    }
}

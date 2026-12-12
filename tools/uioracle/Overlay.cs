using System.Reflection;
using System.Runtime.Loader;
using Mono.Cecil;
using Mono.Cecil.Cil;

namespace UiOracle;

/// <summary>
/// The install's Unity modules run as they are, except that each InternalCall gets a body: a call to its
/// stand-in in UiNative.Icalls, or a throw that names it. Copies go to out/uioracle/overlay/, never into the tree.
/// </summary>
internal static class Overlay
{
    const string StandIns = "UiNative.Icalls";

    static string _managed = "";
    static string _outDir = "";

    /// Every assembly the DLL under test asks for comes from the install, through the overlay when it has icalls.
    public static void Install(string managed, string dir = "overlay")
    {
        _managed = managed;
        _outDir = Path.Combine(RepoRoot(), "out", "uioracle", dir,Path.GetFileName(Path.GetFullPath(Path.Combine(managed, "..", ".."))));
        AssemblyLoadContext.Default.Resolving += (ctx, name) =>
        {
            var source = Path.Combine(_managed, name.Name + ".dll");
            return File.Exists(source) ? ctx.LoadFromAssemblyPath(Path.GetFullPath(Routed(source))) : null;
        };
    }

    public static int List(string managed)
    {
        Install(managed);
        foreach (var module in new[] { "UnityEngine.CoreModule", "UnityEngine.UIModule" })
        {
            var (modelled, total) = Build(Path.Combine(managed, module + ".dll"), Path.Combine(_outDir, module + ".dll"));
            Console.WriteLine($"{module}: {total} icalls, {modelled.Count} modelled");
            foreach (var m in modelled) Console.WriteLine("  " + m);
        }
        return 0;
    }

    static string RepoRoot()
    {
        for (var dir = new DirectoryInfo(AppContext.BaseDirectory); dir is not null; dir = dir.Parent)
            if (File.Exists(Path.Combine(dir.FullName, "Cargo.toml")) && Directory.Exists(Path.Combine(dir.FullName, "tools"))) return dir.FullName;
        throw new DirectoryNotFoundException("uioracle must run from inside the repo (out/uioracle/overlay)");
    }

    static string Routed(string source)
    {
        var target = Path.Combine(_outDir, Path.GetFileName(source));
        var newest = new[] { source, typeof(Overlay).Assembly.Location, typeof(UiNative.Icalls).Assembly.Location }.Max(File.GetLastWriteTimeUtc);
        if (File.Exists(target)) return File.GetLastWriteTimeUtc(target) > newest ? target : Build(source, target).Total > 0 ? target : source;
        if (File.Exists(target + ".plain") && File.GetLastWriteTimeUtc(target + ".plain") > newest) return source;
        if (Build(source, target).Total > 0) return target;
        File.WriteAllText(target + ".plain", "");
        return source;
    }

    static (List<string> Modelled, int Total) Build(string source, string target)
    {
        // Read with Cecil: reflecting on the stand-ins would load the very assemblies being routed.
        using var nativeAsm = AssemblyDefinition.ReadAssembly(typeof(UiNative.Icalls).Assembly.Location);
        var standIns = nativeAsm.MainModule.GetType(StandIns).Methods.Where(m => m.IsPublic && m.IsStatic).ToDictionary(m => m.Name, m => m.Parameters.Count);
        var resolver = new DefaultAssemblyResolver();
        resolver.AddSearchDirectory(_managed);
        using var asm = AssemblyDefinition.ReadAssembly(source, new ReaderParameters { AssemblyResolver = resolver });
        var module = asm.MainModule;
        var native = new AssemblyNameReference("UiNative", new Version(1, 0, 0, 0));
        var icalls = new TypeReference("UiNative", "Icalls", module, native);
        var exception = new TypeReference("System", "Exception", module, module.TypeSystem.CoreLibrary);
        var missing = new MethodReference("Missing", exception, icalls) { Parameters = { new ParameterDefinition(module.TypeSystem.String) } };
        var modelled = new List<string>();
        int total = 0;
        foreach (var method in AllTypes(module).SelectMany(t => t.Methods).Where(m => !m.HasBody && !m.IsAbstract && !m.IsRuntime))
        {
            total++;
            string name = StandInName(method);
            // A `…__raw` stand-in also gets each by-ref parameter of a non-public type, as its address.
            bool raw = standIns.ContainsKey(name + "__raw");
            if (raw) name += "__raw";
            var kept = Kept(method, raw ? module.TypeSystem.IntPtr : null);
            bool has = standIns.TryGetValue(name, out int arity) && arity == kept.Count && !method.DeclaringType.HasGenericParameters && !method.HasGenericParameters;
            method.ImplAttributes = Mono.Cecil.MethodImplAttributes.IL | Mono.Cecil.MethodImplAttributes.Managed;
            // Cecil's PInvokeInfo setter raises the flag again: clear the flag last.
            if (method.HasPInvokeInfo) method.PInvokeInfo = null;
            method.IsPInvokeImpl = false;
            method.Body = new Mono.Cecil.Cil.MethodBody(method);
            var il = method.Body.GetILProcessor();
            if (has)
            {
                var call = new MethodReference(name, method.ReturnType, icalls);
                foreach (var (arg, type) in kept)
                {
                    call.Parameters.Add(new ParameterDefinition(type));
                    il.Emit(OpCodes.Ldarg, arg);
                    if (raw && type == module.TypeSystem.IntPtr) il.Emit(OpCodes.Conv_U);
                }
                il.Emit(OpCodes.Call, call);
                il.Emit(OpCodes.Ret);
                modelled.Add(method.DeclaringType.FullName + "::" + method.Name);
            }
            else
            {
                il.Emit(OpCodes.Ldstr, method.DeclaringType.FullName + "::" + method.Name);
                il.Emit(OpCodes.Call, missing);
                il.Emit(OpCodes.Throw);
            }
        }
        if (total == 0) return (modelled, 0);
        if (modelled.Count > 0) module.AssemblyReferences.Add(native);
        Directory.CreateDirectory(Path.GetDirectoryName(target)!);
        asm.Write(target);
        return (modelled, total);
    }

    static string StandInName(MethodDefinition method) => method.DeclaringType.FullName.Replace('.', '_').Replace('/', '_') + "__" + method.Name;

    /// The arguments a stand-in receives: `this`, then every parameter of a public type.
    static List<(int Arg, TypeReference Type)> Kept(MethodDefinition method, TypeReference? address = null)
    {
        var kept = new List<(int Arg, TypeReference Type)>();
        if (method.HasThis) kept.Add((0, method.DeclaringType.IsValueType ? new ByReferenceType(method.DeclaringType) : method.DeclaringType));
        foreach (var p in method.Parameters)
        {
            if (Public(p.ParameterType)) kept.Add((p.Index + (method.HasThis ? 1 : 0), p.ParameterType));
            else if (address is not null && p.ParameterType.IsByReference) kept.Add((p.Index + (method.HasThis ? 1 : 0), address));
        }
        return kept;
    }

    /// The stand-in signature each InternalCall of a type expects (what to write in tools/uioracle/native).
    public static int Icalls(string managed, string type)
    {
        var resolver = new DefaultAssemblyResolver();
        resolver.AddSearchDirectory(managed);
        foreach (var module in new[] { "UnityEngine.CoreModule", "UnityEngine.UIModule" })
        {
            using var asm = AssemblyDefinition.ReadAssembly(Path.Combine(managed, module + ".dll"), new ReaderParameters { AssemblyResolver = resolver });
            foreach (var method in AllTypes(asm.MainModule).Where(t => t.FullName == type || t.Name == type).SelectMany(t => t.Methods).Where(m => !m.HasBody && !m.IsAbstract && !m.IsRuntime))
            {
                string dropped = string.Join(", ", method.Parameters.Where(p => !Public(p.ParameterType)).Select(p => p.ParameterType.Name + " " + p.Name));
                Console.WriteLine($"{method.ReturnType.Name} {StandInName(method)}({string.Join(", ", Kept(method).Select(k => k.Type.Name))}){(dropped.Length > 0 ? "   dropped: " + dropped : "")}");
            }
        }
        return 0;
    }

    static IEnumerable<TypeDefinition> AllTypes(ModuleDefinition module)
    {
        var stack = new Stack<TypeDefinition>(module.Types);
        while (stack.Count > 0)
        {
            var t = stack.Pop();
            yield return t;
            foreach (var n in t.NestedTypes) stack.Push(n);
        }
    }

    /// A stand-in is compiled against the install's DLL, so it cannot name a non-public type.
    static bool Public(TypeReference type)
    {
        while (type is TypeSpecification spec && type is not GenericInstanceType) type = spec.ElementType;
        if (type is GenericParameter) return true;
        TypeDefinition? def;
        try
        {
            def = type.Resolve();
        }
        catch (AssemblyResolutionException)
        {
            return true;
        }
        for (; def is not null; def = def.DeclaringType)
            if (!(def.IsPublic || def.IsNestedPublic)) return false;
        return true;
    }
}

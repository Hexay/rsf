using ICSharpCode.Decompiler.IL;
using Mono.Cecil;
using Mono.Cecil.Cil;

namespace Rsre.Emit;

/// <summary>
/// IL float32 locals the decompiler inlined away. Mono rounds at each <c>stloc</c> to an f32 local, so a
/// body that lost one can't be made exact from the ILAst (DESIGN.md § Floats).
/// </summary>
internal sealed class FloatLocals(string managedDir)
{
    private readonly Dictionary<string, ModuleDefinition> _modules = new();

    public List<string> Inlined(string assembly, int token, ILFunction fn)
    {
        if (!_modules.TryGetValue(assembly, out var module))
        {
            var resolver = new DefaultAssemblyResolver();
            resolver.AddSearchDirectory(managedDir);
            _modules[assembly] = module = ModuleDefinition.ReadModule(Path.Combine(managedDir, assembly + ".dll"), new ReaderParameters { AssemblyResolver = resolver });
        }
        if (module.LookupToken(token) is not MethodDefinition { HasBody: true } m) return new List<string>();
        var stored = new HashSet<int>();
        var loaded = new HashSet<int>();
        foreach (var ins in m.Body.Instructions)
        {
            if (LocalOf(ins, m.Body) is not { } v || v.VariableType.FullName != "System.Single") continue;
            if (ins.OpCode.Code is Code.Stloc or Code.Stloc_S or Code.Stloc_0 or Code.Stloc_1 or Code.Stloc_2 or Code.Stloc_3) stored.Add(v.Index);
            else loaded.Add(v.Index);
        }
        var kept = fn.Descendants.OfType<StLoc>().Select(s => s.Variable)
            .Where(v => v.Kind != VariableKind.StackSlot && v.Index is not null).Select(v => v.Index!.Value).ToHashSet();
        return stored.Where(i => loaded.Contains(i) && !kept.Contains(i)).Select(i => "V_" + i).ToList();
    }

    private static VariableDefinition? LocalOf(Instruction ins, MethodBody body) => ins.OpCode.Code switch
    {
        Code.Stloc_0 or Code.Ldloc_0 => body.Variables[0],
        Code.Stloc_1 or Code.Ldloc_1 => body.Variables[1],
        Code.Stloc_2 or Code.Ldloc_2 => body.Variables[2],
        Code.Stloc_3 or Code.Ldloc_3 => body.Variables[3],
        Code.Stloc or Code.Stloc_S or Code.Ldloc or Code.Ldloc_S or Code.Ldloca or Code.Ldloca_S => ins.Operand as VariableDefinition,
        _ => null,
    };
}

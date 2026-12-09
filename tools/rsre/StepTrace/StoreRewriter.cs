using Mono.Cecil;
using Mono.Cecil.Cil;
using Mono.Cecil.Rocks;

namespace Rsre.StepTrace;

/// <summary>One logged value: a store (stloc/starg/stfld/stsfld, a property setter call) or a return, at its original IL offset.</summary>
internal sealed record Site(int Id, string Method, int IlOffset, string Kind, string Target, string Type, string Log);

/// <summary>
/// Makes each store and value return of a method log its value before it happens. The store
/// instruction itself becomes <c>dup</c> (branch and handler targets keep pointing at it), followed
/// by <c>[box T] ldc.i4 site; call RsfStep::X; &lt;the store&gt;</c>. <c>RsfStep</c>'s methods are
/// InternalCalls the host (mono-oracle) registers: <c>(value, site)</c>.
/// </summary>
internal sealed class StoreRewriter
{
    private static readonly string[] Logs = ["I4", "I8", "R4", "R8", "Ref", "Box"];

    private readonly Dictionary<ModuleDefinition, Dictionary<string, MethodReference>> _loggers = new();
    public List<Site> Sites { get; } = new();

    /// <summary>Rewrites <paramref name="m"/> in place; its sites are appended to <see cref="Sites"/>.</summary>
    public void Rewrite(MethodDefinition m, string key)
    {
        var body = m.Body;
        var loggers = LoggersFor(m.Module);
        // original offsets before SimplifyMacros/insertions move them
        var stores = body.Instructions.Select(i => (Ins: i, i.Offset)).Where(p => Logged(m, p.Ins) is not null).ToList();
        body.SimplifyMacros();
        var il = body.GetILProcessor();
        foreach (var (ins, offset) in stores)
        {
            if (ins.Previous?.OpCode.OpCodeType == OpCodeType.Prefix) continue;
            var (kind, target, type) = Logged(m, ins)!.Value;
            var log = LogFor(type);
            if (log is null) continue;
            var site = new Site(Sites.Count, key, offset, kind, target, type.FullName, log);
            Sites.Add(site);
            var store = Clone(il, ins);
            ins.OpCode = OpCodes.Dup;
            ins.Operand = null;
            var after = new List<Instruction>();
            if (log == "Box") after.Add(il.Create(OpCodes.Box, m.Module.ImportReference(type)));
            after.Add(il.Create(OpCodes.Ldc_I4, site.Id));
            after.Add(il.Create(OpCodes.Call, loggers[log]));
            after.Add(store);
            var at = ins;
            foreach (var a in after) { il.InsertAfter(at, a); at = a; }
        }
        body.OptimizeMacros();
    }

    /// <summary>The store's kind, target name and value type; null for anything not logged.</summary>
    private static (string Kind, string Target, TypeReference Type)? Logged(MethodDefinition m, Instruction i)
    {
        var c = i.OpCode.Code;
        if (c is Code.Stloc or Code.Stloc_S or Code.Stloc_0 or Code.Stloc_1 or Code.Stloc_2 or Code.Stloc_3)
        {
            var v = LocalOf(m.Body, i);
            return ("stloc", "V_" + v.Index, v.VariableType);
        }
        if (c is Code.Starg or Code.Starg_S && i.Operand is ParameterDefinition p)
            return ("starg", p.Name, p.ParameterType);
        if (c is Code.Stfld or Code.Stsfld && i.Operand is FieldReference f)
            return (c == Code.Stfld ? "stfld" : "stsfld", f.DeclaringType.Name + "." + f.Name, f.FieldType);
        // a property setter is a store: [obj,] value on the stack, as stfld
        if (c is Code.Call or Code.Callvirt && i.Operand is MethodReference { Name: var n, Parameters.Count: 1 } s
            && n.StartsWith("set_", StringComparison.Ordinal) && s.ReturnType.MetadataType == MetadataType.Void)
            return ("set", s.DeclaringType.Name + "." + n[4..], s.Parameters[0].ParameterType);
        if (c == Code.Ret && m.ReturnType.MetadataType != MetadataType.Void)
            return ("ret", "return", m.ReturnType);
        return null;
    }

    private static VariableDefinition LocalOf(MethodBody body, Instruction i) => i.OpCode.Code switch
    {
        Code.Stloc_0 => body.Variables[0],
        Code.Stloc_1 => body.Variables[1],
        Code.Stloc_2 => body.Variables[2],
        Code.Stloc_3 => body.Variables[3],
        _ => (VariableDefinition)i.Operand,
    };

    /// <summary>Which RsfStep method takes a value of <paramref name="t"/>; null = not logged (byref, pointer, generic, native int).</summary>
    private static string? LogFor(TypeReference t)
    {
        if (t.IsByReference || t.IsPointer || t.IsGenericParameter || t.ContainsGenericParameter || t.IsPinned) return null;
        var def = Resolve(t);
        if (def is { IsEnum: true }) t = def.Fields.First(f => !f.IsStatic).FieldType;
        return t.MetadataType switch
        {
            MetadataType.Boolean or MetadataType.Char or MetadataType.SByte or MetadataType.Byte or MetadataType.Int16
                or MetadataType.UInt16 or MetadataType.Int32 or MetadataType.UInt32 => "I4",
            MetadataType.Int64 or MetadataType.UInt64 => "I8",
            MetadataType.Single => "R4",
            MetadataType.Double => "R8",
            MetadataType.IntPtr or MetadataType.UIntPtr or MetadataType.TypedByReference => null,
            _ => t.IsValueType || def is { IsValueType: true } ? "Box" : "Ref",
        };
    }

    private static TypeDefinition? Resolve(TypeReference t)
    {
        try { return t.Resolve(); }
        catch (AssemblyResolutionException) { return null; }
    }

    private static Instruction Clone(ILProcessor il, Instruction i) => i.Operand switch
    {
        VariableDefinition v => il.Create(i.OpCode, v),
        ParameterDefinition p => il.Create(i.OpCode, p),
        FieldReference f => il.Create(i.OpCode, f),
        MethodReference r => il.Create(i.OpCode, r),
        null => il.Create(i.OpCode),
        _ => throw new InvalidOperationException($"unexpected store operand {i}"),
    };

    /// <summary>The module's <c>RsfStep</c> class (added once): one InternalCall per value kind.</summary>
    private Dictionary<string, MethodReference> LoggersFor(ModuleDefinition module)
    {
        if (_loggers.TryGetValue(module, out var have)) return have;
        var ts = module.TypeSystem;
        var type = new TypeDefinition("", "RsfStep", TypeAttributes.Public | TypeAttributes.Abstract | TypeAttributes.Sealed | TypeAttributes.BeforeFieldInit, ts.Object);
        module.Types.Add(type);
        var value = new Dictionary<string, TypeReference> { ["I4"] = ts.Int32, ["I8"] = ts.Int64, ["R4"] = ts.Single, ["R8"] = ts.Double, ["Ref"] = ts.Object, ["Box"] = ts.Object };
        var made = new Dictionary<string, MethodReference>();
        foreach (var name in Logs)
        {
            var md = new MethodDefinition(name, MethodAttributes.Public | MethodAttributes.Static | MethodAttributes.HideBySig, ts.Void)
            {
                ImplAttributes = MethodImplAttributes.InternalCall,
            };
            md.Parameters.Add(new ParameterDefinition("value", ParameterAttributes.None, value[name]));
            md.Parameters.Add(new ParameterDefinition("site", ParameterAttributes.None, ts.Int32));
            type.Methods.Add(md);
            made[name] = md;
        }
        _loggers[module] = made;
        return made;
    }
}

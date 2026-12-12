using System.Text;
using ICSharpCode.Decompiler.IL;
using ICSharpCode.Decompiler.TypeSystem;

namespace Rsre.Emit;

/// <summary>Locals and parameters: declarations, names, reads and stores.</summary>
internal sealed partial class Translator
{
    private void DeclareLocals(ILFunction fn, StringBuilder body)
    {
        foreach (var v in fn.Variables.Where(v => v.Kind != VariableKind.Parameter && v.LoadCount + v.StoreCount + v.AddressCount > 0).OrderBy(v => v.Name))
        {
            var rt = RustTy.Of(StackSlotType(v) ?? v.Type);
            if (rt == Rt.F32 && v.Kind == VariableKind.StackSlot) rt = Rt.Wide;
            var name = Unique(v.Name ?? "v");
            _vars[v] = (name, rt);
            if (rt is Rt.Unsupported or Rt.Unit)
                body.AppendLine($"    let mut {name}: () = (); // {v.Type.FullName}: no Rust type");
            else if (_s.Cells.Contains(v))
                body.AppendLine($"    let {name}: std::rc::Rc<std::cell::Cell<{RustTy.Name(rt)}>> = std::rc::Rc::new(std::cell::Cell::new({RustTy.Default(rt)}));");
            else
                body.AppendLine($"    let mut {name}: {RustTy.Name(rt)} = {RustTy.Default(rt)};");
        }
    }

    /// <summary>
    /// A stack slot or named-argument temp the ILAst types <c>object</c> (any O-typed value, a struct
    /// included): the type its stores agree on, or null to keep <c>object</c>.
    /// </summary>
    private static IType? StackSlotType(ILVariable v)
    {
        if (v.Kind is not (VariableKind.StackSlot or VariableKind.NamedArgument) || !v.Type.IsKnownType(KnownTypeCode.Object)) return null;
        var types = v.StoreInstructions.OfType<StLoc>().Select(s => TypeOf(s.Value)).ToList();
        return types.Count > 0 && types.All(t => t is not null && t.Equals(types[0])) ? types[0] : null;
    }

    private string SafeName(Rt rt, IType t)
    {
        if (rt == Rt.Unsupported) { Todo("return type " + t.FullName); return "()"; }
        return RustTy.Name(rt);
    }

    private (string Decl, Rt Ty) ParamType(IType t)
    {
        if (t is ByReferenceType br)
        {
            var e = RustTy.Of(br.ElementType);
            if (e is Rt.Unsupported or Rt.Unit) { Todo("by-ref parameter " + t.FullName); return ("()", Rt.Unsupported); }
            return ("&mut " + RustTy.Name(e), e);
        }
        var rt = RustTy.Of(t);
        if (rt is Rt.Unsupported) { Todo("parameter type " + t.FullName); return ("()", Rt.Unsupported); }
        return (RustTy.Name(rt), rt);
    }

    private string Unique(string name)
    {
        var id = Names.Ident(name);
        if (id.StartsWith("r#", StringComparison.Ordinal)) id = id[2..] + "_";
        var n = id;
        for (var i = 2; !_s.Used.Add(n); i++) n = id + i;
        return n;
    }

    private (string Name, Rt Ty) Var(ILVariable v) =>
        _vars.TryGetValue(v, out var x) ? x : throw new Unsupported("variable " + v.Name);

    /// <summary>A variable's value (a captured cell reads through <c>get</c>).</summary>
    private RExpr Read(ILVariable v)
    {
        var (name, ty) = Var(v);
        if (ty is Rt.Unsupported or Rt.Unit) throw new Unsupported("local of type " + v.Type.FullName);
        return new RExpr(_s.Cells.Contains(v) ? name + ".get()" : name, ty);
    }

    /// <summary>A store of <paramref name="code"/> (already of the variable's type).</summary>
    private string Write(ILVariable v, string code)
    {
        var (name, ty) = Var(v);
        if (ty is Rt.Unsupported or Rt.Unit) throw new Unsupported("local of type " + v.Type.FullName);
        return _s.Cells.Contains(v) ? $"{name}.set({code})" : $"{name} = {code}";
    }

    private string Assign(StLoc st) => Write(st.Variable, Coerce.To(Expr(st.Value), Var(st.Variable).Ty));
}

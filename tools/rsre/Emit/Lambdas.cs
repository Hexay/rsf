using System.Text;
using ICSharpCode.Decompiler.IL;
using ICSharpCode.Decompiler.TypeSystem;

namespace Rsre.Emit;

/// <summary>
/// Lambdas as Rust closures (DESIGN.md § Lambdas). The closure is boxed and handed to the delegate
/// type's <c>__closure</c> member, which returns the delegate's handle; invoking the delegate is its
/// <c>Invoke</c> member. A captured local someone may store lives in an <c>Rc&lt;Cell&lt;T&gt;&gt;</c>
/// shared by the method and every closure (C# captures variables, not values).
/// </summary>
internal sealed partial class Translator
{
    /// <summary>Variables a nested function touches that belong to an enclosing one, except parameters never stored (a copy is exact).</summary>
    private static IEnumerable<ILVariable> Captured(ILFunction top)
    {
        var set = new HashSet<ILVariable>();
        foreach (var inst in top.Descendants)
        {
            if (inst is not IInstructionWithVariableOperand { Variable: var v }) continue;
            if (v.Function == inst.Ancestors.OfType<ILFunction>().First()) continue;
            if (v.Kind == VariableKind.Parameter && v.StoreCount <= 1 && v.AddressCount == 0) continue;
            set.Add(v);
        }
        return set;
    }

    private RExpr Lambda(ILFunction lf)
    {
        if (lf.Kind != ILFunctionKind.Delegate || lf.IsAsync || lf.IsIterator || lf.DelegateType is not { } dt)
            throw new Unsupported($"{lf.Kind} function");
        var invoke = dt.GetDelegateInvokeMethod() ?? throw new Unsupported("delegate type " + dt.FullName);
        if (lf.Variables.Any(v => v.Kind == VariableKind.Parameter && v.Index < 0 && v.LoadCount + v.AddressCount > 0))
            throw new Unsupported("lambda reads its closure object");
        var ret = RustTy.Of(invoke.ReturnType);
        var tys = invoke.Parameters.Select(p => p.Type is ByReferenceType ? Rt.Unsupported : RustTy.Of(p.Type)).ToList();
        if (ret is Rt.Unsupported || tys.Contains(Rt.Unsupported)) throw new Unsupported("lambda of type " + dt.FullName);
        var child = new Translator(this);
        var (ps, body) = child.ClosureBody(lf, ret);
        var retS = ret == Rt.Unit ? "" : " -> " + RustTy.Name(ret);
        var sig = string.Concat(tys.Select(t => ", " + RustTy.Name(t)));
        var traitSig = string.Concat(tys.Select(t => ", " + RustTy.TraitName(t)));
        var traitRet = ret == Rt.Unit ? "" : " -> " + RustTy.TraitName(ret);
        var member = _traits.Use(new TraitItem(Trait(dt), Names.Type(dt) + "__closure", $"f: Box<dyn FnMut(&mut Self{traitSig}){traitRet}>", "Self::R", dt.ReflectionName + " (lambda)", "closure"));
        var clones = lf.Descendants.OfType<IInstructionWithVariableOperand>().Select(i => i.Variable)
            .Where(v => _s.Cells.Contains(v) && _vars.ContainsKey(v)).Distinct().Select(v => $"let {_vars[v].Name} = {_vars[v].Name}.clone(); ");
        var f = Temp();
        var code = $"{{ {string.Concat(clones)}let {f}: Box<dyn FnMut(&mut C{sig}){retS}> = Box::new(move |cx: &mut C{string.Concat(ps.Select(p => ", " + p))}|{retS} {{\n{body}}}); cx.{member}({f}) }}";
        return new RExpr(code, Rt.Ref);
    }

    /// <summary>This (child) translator's closure: its parameter list and its body.</summary>
    private (List<string> Params, string Body) ClosureBody(ILFunction lf, Rt ret)
    {
        _body = (BlockContainer)lf.Body;
        _ret = ret;
        var ps = new List<string>();
        var sb = new StringBuilder();
        foreach (var v in lf.Variables.Where(v => v.Kind == VariableKind.Parameter && v.Index >= 0).OrderBy(v => v.Index))
        {
            var rt = v.Type is ByReferenceType ? Rt.Unsupported : RustTy.Of(v.Type);
            if (rt is Rt.Unsupported) throw new Unsupported("lambda parameter of type " + v.Type.FullName);
            var name = Unique(v.Name ?? "p" + v.Index);
            _vars[v] = (name, rt);
            ps.Add($"mut {name}: {RustTy.Name(rt)}");
            if (_s.Cells.Contains(v)) sb.AppendLine($"    let {name} = std::rc::Rc::new(std::cell::Cell::new({name}));");
        }
        DeclareLocals(lf, sb);
        EmitContainer(_body);
        if (ret != Rt.Unit && ret != Rt.Never) Line("unreachable!()");
        return (ps, sb.ToString() + _sb);
    }
}

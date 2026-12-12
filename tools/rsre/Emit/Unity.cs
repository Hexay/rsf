using ICSharpCode.Decompiler.IL;
using ICSharpCode.Decompiler.TypeSystem;

namespace Rsre.Emit;

/// <summary>Unity math (DESIGN.md § Floats): rsf-unity's tagged fns, never a binding and never a std stand-in.</summary>
internal sealed partial class Translator
{
    private static string Desc(IMethod m) => $"{m.DeclaringType.Name}.{m.Name}({string.Join(",", m.Parameters.Select(p => p.Type.Name))})";

    private UnityFn Ported(IMethod m, int arity)
    {
        var f = _unity.Find(m, arity) ?? throw new Unsupported("unported Unity built-in " + Desc(m));
        return f;
    }

    /// <summary>
    /// Argument <paramref name="i"/> of <paramref name="f"/> as its Rust parameter takes it: a <c>&amp;T</c>
    /// borrows the value, and a <c>&amp;Rows3x4</c> borrows a matrix's first three rows (the fns that take
    /// one ignore row 3).
    /// </summary>
    private static string Lend(UnityFn f, int i, string value)
    {
        var t = f.Types is { } ts && i < ts.Length ? ts[i] : "";
        if (!t.StartsWith('&') || t.StartsWith("&mut", StringComparison.Ordinal)) return value;
        return t.EndsWith("Rows3x4", StringComparison.Ordinal) ? $"&{{ let m = {value}; [m[0], m[1], m[2]] }}" : $"&{value}";
    }

    private RExpr UnityCall(CallInstruction call)
    {
        var m = call.Method;
        if (call is NewObj) return UnityNew(m, call.Arguments);
        if (Builtins.Find(m) is { } b) return b(call.Arguments.Select(Expr).ToList());
        if (m.DeclaringType.FullName == "UnityEngine.Mathf" && m.Name is "Min" or "Max" && m.Parameters is [{ Type: ArrayType at }]) return ParamsExtreme(m.Name, at, call.Arguments[0]);
        if (_unity.Find(m, m.Parameters.Count + (m.IsStatic ? 0 : 1)) is null && IsHelper(m)) return HelperCall(m, call.Arguments);
        var f = Ported(m, m.Parameters.Count + (m.IsStatic ? 0 : 1));
        var args = new List<string>();
        var copies = new List<Copy>();
        var i = 0;
        if (!m.IsStatic)
        {
            var self = call.Arguments[0];
            if (f.ByRef[0]) AddRef(self);
            else args.Add(Lend(f, 0, Value(self)));
            i = 1;
        }
        foreach (var p in m.Parameters)
        {
            var arg = call.Arguments[i];
            if (f.ByRef[i]) AddRef(arg);
            else if (p.Type is ByReferenceType && p.ReferenceKind != ReferenceKind.In) throw new Unsupported($"rsf-unity signature differs: {f.Path} for {Desc(m)}");
            else if (p.Type is ByReferenceType br)
            {
                var pt = RustTy.Of(br.ElementType);
                if (pt is Rt.Unsupported) throw new Unsupported("Unity argument of type " + br.ElementType.FullName);
                args.Add(Lend(f, i, Coerce.To(Load(arg), pt)));
            }
            else
            {
                var pt = RustTy.Of(p.Type);
                if (pt is Rt.Unsupported) throw new Unsupported("Unity argument of type " + p.Type.FullName);
                args.Add(Lend(f, i, Coerce.To(Expr(arg), pt)));
            }
            i++;
        }
        var ret = RustTy.Of(m.ReturnType);
        if (ret is Rt.Unsupported) throw new Unsupported("Unity return type " + m.ReturnType.FullName);
        // rsf-unity fns are pure: a by-ref field argument is copied in and out exactly
        return copies.Count == 0 ? new RExpr($"{f.Path}({string.Join(", ", args)})", ret) : WithCopies(xs => $"{f.Path}({string.Join(", ", xs)})", args, copies, ret);

        void AddRef(ILInstruction a)
        {
            var (code, copy) = RefArg(a, copy: true, args.Count);
            args.Add(code);
            if (copy is not null) copies.Add(copy);
        }
    }

    /// <summary>
    /// A static math helper Facepunch wrote in C# (Vector3Ex, Mathx) that no rsf-unity fn ports: managed IL like
    /// any game method, so it is emitted too (<see cref="Helpers"/>) and called directly, never bound.
    /// </summary>
    private bool IsHelper(IMethod m) => _s.EmitsHelper is { } can && m.IsStatic && m.TypeArguments.Count == 0 && m.HasBody
        && FieldAlias.IsGame(m.ParentModule?.AssemblyName) && can(m);

    private RExpr HelperCall(IMethod m, IReadOnlyList<ILInstruction> argInsts)
    {
        var ret = RustTy.Of(m.ReturnType);
        if (ret is Rt.Unsupported) throw new Unsupported("return type " + m.ReturnType.FullName);
        var args = new List<string>();
        var copies = new List<Copy>();
        foreach (var (p, arg) in m.Parameters.Zip(argInsts))
        {
            if (p.Type is ByReferenceType pbr)
            {
                if (RustTy.Of(pbr.ElementType) is Rt.Unsupported) throw new Unsupported("by-ref argument of type " + pbr.ElementType.FullName);
                var (code, copy) = RefArg(arg, Unaliased(m, arg, false), args.Count);
                args.Add(code);
                if (copy is not null) copies.Add(copy);
                continue;
            }
            var pt = RustTy.Of(p.Type);
            if (pt is Rt.Unsupported) throw new Unsupported("argument of type " + p.Type.FullName);
            args.Add(Coerce.To(Expr(arg), pt));
        }
        _s.Helpers.Add((IMethod)m.MemberDefinition);
        var fn = Names.EmittedFn(m);
        return copies.Count == 0 ? new RExpr(FnCall(fn, args), ret) : WithCopies(xs => $"{fn}({string.Join(", ", xs.Prepend("cx"))})", args, copies, ret);
    }

    /// <summary><c>Mathf.Min/Max(params T[])</c>: Unity's managed loop over the array handle (0 when empty, the first extreme on ties).</summary>
    private RExpr ParamsExtreme(string name, ArrayType at, ILInstruction arr)
    {
        var ety = RustTy.Of(at.ElementType);
        if (ety is not (Rt.I32 or Rt.F32)) throw new Unsupported($"unported Unity built-in Mathf.{name}({at.ElementType.Name}[])");
        var t = RustTy.TraitName(ety);
        var get = _traits.Use(new TraitItem(Trait(at), Names.Type(at) + "__get", "a: Self::R, i: i32", t, at.ReflectionName + "[i]", "element"));
        var (a, n, r, i, x) = (Temp(), Temp(), Temp(), Temp(), Temp());
        var cmp = name == "Min" ? "<" : ">";
        return new RExpr($"{{ let {a} = {Coerce.To(Expr(arr), Rt.Ref)}; let {n} = cx.len({a}); if {n} == 0 {{ {RustTy.Default(ety)} }} else {{ let mut {r} = cx.{get}({a}, 0i32); "
            + $"for {i} in 1..{n} {{ let {x} = cx.{get}({a}, {i}); if {x} {cmp} {r} {{ {r} = {x}; }} }} {r} }} }}", ety);
    }

    /// <summary><c>v.P op= x</c> on a Unity value at <paramref name="addr"/>: tagged getter and setter, the setter on a copy stored back.</summary>
    private Place UnityPropertyPlace(ILInstruction addr, IMethod getter, IMethod setter, Rt ty)
    {
        var (fg, fs) = (Ported(getter, 1), Ported(setter, 2));
        if (fg.ByRef[0] || !fs.ByRef[0]) throw new Unsupported($"rsf-unity signature differs: {fs.Path} for {Desc(setter)}");
        var p = Place(addr);
        return new Place(p.Prelude, $"{fg.Path}({Lend(fg, 0, p.Get)})",
            v => $"{{ let mut s = {p.Get}; {fs.Path}(&mut s, {Lend(fs, 1, v)}); {p.Set("s")} }}", ty);
    }

    /// <summary><c>new V(args)</c> for a Unity value type: a tagged rsf-unity constructor.</summary>
    private RExpr UnityNew(IMethod m, IReadOnlyList<ILInstruction> args)
    {
        var rt = RustTy.Of(m.DeclaringType);
        if (m.DeclaringType.FullName == "UnityEngine.Vector3" && m.Parameters.Count == 3 && m.Parameters.All(p => p.Type is not ByReferenceType))
            return new RExpr($"rsf_physics::v3({string.Join(", ", args.Select(a => Coerce.To(Expr(a), Rt.F32)))})", Rt.Vec3);
        if (rt is Rt.Unsupported) throw new Unsupported("unported Unity built-in " + Desc(m));
        var f = Ported(m, m.Parameters.Count);
        var vs = new List<string>();
        foreach (var (p, a) in m.Parameters.Zip(args))
        {
            if (p.Type is ByReferenceType) throw new Unsupported("unported Unity built-in " + Desc(m));
            var pt = RustTy.Of(p.Type);
            if (pt is Rt.Unsupported) throw new Unsupported("Unity argument of type " + p.Type.FullName);
            vs.Add(Lend(f, vs.Count, Coerce.To(Expr(a), pt)));
        }
        return new RExpr($"{f.Path}({string.Join(", ", vs)})", rt);
    }

    /// <summary>A static Unity method over evaluated values (operators of compound assignments).</summary>
    private RExpr UnityStatic(IMethod m, IReadOnlyList<RExpr> args)
    {
        if (!m.IsStatic || m.Parameters.Any(p => p.Type is ByReferenceType)) throw new Unsupported("unported Unity built-in " + Desc(m));
        var f = Ported(m, m.Parameters.Count);
        var ret = RustTy.Of(m.ReturnType);
        if (ret is Rt.Unsupported) throw new Unsupported("Unity return type " + m.ReturnType.FullName);
        var vs = m.Parameters.Zip(args).Select((z, i) => Lend(f, i, Coerce.To(z.Second, RustTy.Of(z.First.Type))));
        return new RExpr($"{f.Path}({string.Join(", ", vs)})", ret);
    }
}

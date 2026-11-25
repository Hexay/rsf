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
        var f = Ported(m, m.Parameters.Count + (m.IsStatic ? 0 : 1));
        var args = new List<string>();
        var copies = new List<(string Pre, string Post)>();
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
        return WithCopies(new RExpr($"{f.Path}({string.Join(", ", args)})", ret), args, copies);

        void AddRef(ILInstruction a)
        {
            var (code, pre, post) = RefArg(a, copy: true);
            args.Add(code);
            if (pre.Length > 0) copies.Add((pre, post));
        }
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

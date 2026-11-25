using System.Text;
using ICSharpCode.Decompiler.IL;
using ICSharpCode.Decompiler.TypeSystem;

namespace Rsre.Emit;

/// <summary>
/// One method's ILAst → a Rust fn over the generated traits. Control flow: DESIGN.md § Control flow;
/// expressions: Exprs.cs; calls and places: Calls.cs.
/// </summary>
internal sealed partial class Translator
{
    private readonly TraitSet _traits;
    private readonly UnityMap _unity;
    private readonly ICompilation _comp;
    private readonly StringBuilder _sb = new();
    private readonly Dictionary<ILVariable, (string Name, Rt Ty)> _vars = new();
    private readonly Dictionary<BlockContainer, (string Label, bool Machine)> _containers = new();
    private int _indent = 1;
    private int _labels;
    private BlockContainer _body = null!;
    private Rt _ret;

    /// <summary>Constructs that became <c>todo!</c>, in order.</summary>
    public List<string> Todos { get; } = new();

    public Translator(TraitSet traits, UnityMap unity, ICompilation comp)
    {
        _traits = traits;
        _unity = unity;
        _comp = comp;
    }

    /// <summary>The fn; with <paramref name="refuse"/>, its signature over one <c>todo!</c> (a body the emitter can't make exact).</summary>
    public string Translate(ILFunction fn, IMethod m, string header, string? refuse = null)
    {
        _body = (BlockContainer)fn.Body;
        _ret = RustTy.Of(m.ReturnType);
        var ps = new List<string> { "cx: &mut C" };
        foreach (var v in fn.Variables.Where(v => v.Kind == VariableKind.Parameter))
        {
            var name = Unique(v.Index < 0 ? "this" : v.Name ?? "p" + v.Index);
            var (decl, rt) = ParamType(v.Type);
            _vars[v] = (name, rt);
            ps.Add((v.Index < 0 || decl.StartsWith('&') ? "" : "mut ") + name + ": " + decl);
        }
        var sig = $"pub fn {Names.EmittedFn(m)}<C: Cx>({string.Join(", ", ps)})" + (_ret == Rt.Unit ? "" : " -> " + SafeName(_ret, m.ReturnType));
        if (refuse is not null) return header + sig + " { " + Todo(refuse) + " }\n";
        foreach (var v in fn.Variables.Where(v => v.Kind != VariableKind.Parameter && v.LoadCount + v.StoreCount + v.AddressCount > 0).OrderBy(v => v.Name))
        {
            var rt = RustTy.Of(v.Type);
            if (rt == Rt.F32 && v.Kind == VariableKind.StackSlot) rt = Rt.Wide;
            _vars[v] = (Unique(v.Name ?? "v"), rt);
        }
        var body = new StringBuilder();
        foreach (var (v, (name, rt)) in _vars.Where(kv => kv.Key.Kind != VariableKind.Parameter))
            body.AppendLine(rt is Rt.Unsupported or Rt.Unit
                ? $"    let mut {name}: () = (); // {v.Type.FullName}: no Rust type"
                : $"    let mut {name}: {RustTy.Name(rt)} = {RustTy.Default(rt)};");
        EmitContainer(_body);
        if (_ret != Rt.Unit && _ret != Rt.Unsupported && _ret != Rt.Never) Line("unreachable!()");
        return header + sig + " {\n" + body + _sb + "}\n";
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

    private readonly HashSet<string> _used = new();

    private string Unique(string name)
    {
        var id = Names.Ident(name);
        if (id.StartsWith("r#", StringComparison.Ordinal)) id = id[2..] + "_";
        var n = id;
        for (var i = 2; !_used.Add(n); i++) n = id + i;
        return n;
    }

    private void Line(string s) => _sb.Append(' ', _indent * 4).AppendLine(s);

    private string Todo(string construct)
    {
        Todos.Add(construct);
        return RExpr.Todo(construct).Code;
    }

    private void EmitContainer(BlockContainer c)
    {
        var label = "'c" + _labels++;
        var loops = c.Blocks.Count > 1 || c.EntryPoint.IncomingEdgeCount > 1;
        _containers[c] = (label, c.Blocks.Count > 1);
        if (!loops)
        {
            if (c == _body) { EmitBlock(c.EntryPoint); return; }
            Line(label + ": {");
            Indented(() => EmitBlock(c.EntryPoint));
            Line("}");
            return;
        }
        if (c.Blocks.Count == 1)
        {
            Line(label + ": loop {");
            Indented(() => EmitBlock(c.EntryPoint));
            Line("}");
            return;
        }
        Line($"let mut {label[1..]}_bb: u32 = 0;");
        Line($"{label}: loop {{");
        Indented(() =>
        {
            Line($"match {label[1..]}_bb {{");
            Indented(() =>
            {
                for (var i = 0; i < c.Blocks.Count; i++)
                {
                    Line($"{i} => {{");
                    var b = c.Blocks[i];
                    Indented(() => EmitBlock(b));
                    Line("}");
                }
                Line("_ => unreachable!(),");
            });
            Line("}");
        });
        Line("}");
    }

    private void Indented(Action a)
    {
        _indent++;
        a();
        _indent--;
    }

    private void EmitBlock(Block b)
    {
        foreach (var inst in b.Instructions) EmitStmt(inst);
        if (b.FinalInstruction is not Nop) EmitStmt(b.FinalInstruction);
    }

    private void EmitStmt(ILInstruction inst)
    {
        try
        {
            Stmt(inst);
        }
        catch (Unsupported u)
        {
            Line(Todo(u.Construct) + ";");
        }
    }

    private void Stmt(ILInstruction inst)
    {
        switch (inst)
        {
            case Nop:
                return;
            case Branch:
                Jump(inst, null);
                return;
            case Leave lv:
            {
                if (lv.TargetContainer != _body && lv.Value is not Nop) throw new Unsupported("leave with a value from an inner container");
                Jump(lv, _ret == Rt.Unit || lv.Value is Nop ? null : Coerce.To(Expr(lv.Value), _ret));
                return;
            }
            case IfInstruction ifi:
            {
                Line($"if {Bool(ifi.Condition)} {{");
                Indented(() => EmitStmt(ifi.TrueInst));
                if (ifi.FalseInst is not Nop)
                {
                    Line("} else {");
                    Indented(() => EmitStmt(ifi.FalseInst));
                }
                Line("}");
                return;
            }
            case Block b:
                if (b.Kind != BlockKind.ControlFlow) break;
                EmitBlock(b);
                return;
            case BlockContainer c:
                EmitContainer(c);
                return;
            case SwitchInstruction sw:
                EmitSwitch(sw);
                return;
            case StLoc st:
                Line($"{Assign(st)};");
                return;
            case Throw t:
                Line($"panic!({Names.Str("vanilla throws: " + (TypeOf(t.Argument)?.FullName ?? "?"))});");
                return;
            case UsingInstruction u when IsBclEnumerator(u.Variable.Type):
                // a BCL collection enumerator's Dispose does nothing: the body alone is exact
                Line($"{Var(u.Variable).Name} = {Coerce.To(Expr(u.ResourceExpression), Rt.Ref)};");
                EmitStmt(u.Body);
                return;
            case UsingInstruction u:
                EmitUsing(u);
                return;
            case TryFinally tf:
                EmitScoped(tf.TryBlock, () => EmitStmt(tf.FinallyBlock));
                return;
            case LockInstruction lk:
                // one server thread: the monitor never contends
                Line($"let _ = {Expr(lk.OnExpression).Code};");
                EmitStmt(lk.Body);
                return;
            case TryCatch or TryFault:
                throw new Unsupported(inst.GetType().Name + " (exceptions)");
        }
        var e = Expr(inst);
        Line(e.Ty is Rt.Unit or Rt.Never ? e.Code + ";" : $"let _ = {e.Code};");
    }

    private static bool IsBclEnumerator(IType t) =>
        t.Name == "Enumerator" && t.DeclaringType?.Namespace == "System.Collections.Generic" && t.Kind == TypeKind.Struct;

    private void EmitSwitch(SwitchInstruction sw)
    {
        var (head, rt) = SwitchHead(sw);
        Line(head);
        Indented(() =>
        {
            foreach (var s in Sections(sw))
            {
                Line(SectionPat(s, rt) + " => {");
                Indented(() => EmitStmt(s.Body));
                Line("}");
            }
            if (!sw.Sections.Any(IsDefault)) Line("_ => {}");
        });
        Line("}");
    }

    /// <summary>A value switch (C# switch expression): one arm per section, each the section's value.</summary>
    private RExpr SwitchExpr(SwitchInstruction sw)
    {
        var (head, rt) = SwitchHead(sw);
        var arms = Sections(sw).Select(s => (Pat: SectionPat(s, rt), Value: Expr(s.Body))).ToList();
        var ty = arms.Select(a => Coerce.Stack(a.Value).Ty).FirstOrDefault(t => t != Rt.Never, Rt.Never);
        var body = string.Join(" ", arms.Select(a => $"{a.Pat} => {(a.Value.Ty == Rt.Never ? a.Value.Code : Coerce.To(a.Value, ty))},"));
        var fallback = sw.Sections.Any(IsDefault) ? "" : " _ => unreachable!(),";
        return new RExpr($"{head} {body}{fallback} }}", ty);
    }

    private (string Head, Rt Rt) SwitchHead(SwitchInstruction sw)
    {
        if (sw.Sections.Any(s => s.HasNullLabel)) throw new Unsupported("switch on null/string");
        var v = Coerce.Stack(Expr(sw.Value));
        var rt = v.Ty == Rt.I64 ? Rt.I64 : Rt.I32;
        return ($"match {Coerce.To(v, rt)} {{", rt);
    }

    private static IEnumerable<SwitchSection> Sections(SwitchInstruction sw) => sw.Sections.OrderBy(s => IsDefault(s) ? 1 : 0);

    private static string SectionPat(SwitchSection s, Rt rt) => IsDefault(s)
        ? "_"
        : string.Join(" | ", s.Labels.Intervals.Select(i => i.Start == i.InclusiveEnd
            ? Pat(i.Start, rt)
            : $"{Pat(i.Start, rt)}..={Pat(i.InclusiveEnd, rt)}"));

    private static string Pat(long v, Rt rt) => v == (rt == Rt.I64 ? long.MinValue : int.MinValue) ? RustTy.Name(rt) + "::MIN" : v + RustTy.Name(rt);

    private static bool IsDefault(SwitchSection s) =>
        s.Labels.Intervals.Any(i => i.Start <= int.MinValue || i.InclusiveEnd >= int.MaxValue);
}

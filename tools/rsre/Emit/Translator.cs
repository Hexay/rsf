using System.Text;
using ICSharpCode.Decompiler.IL;
using ICSharpCode.Decompiler.TypeSystem;

namespace Rsre.Emit;

/// <summary>
/// One method's ILAst → a Rust fn over the generated traits. Control flow: DESIGN.md § Control flow;
/// expressions: Exprs.cs; calls: Calls.cs; places: Places.cs; lambdas: Lambdas.cs.
/// </summary>
internal sealed partial class Translator
{
    /// <summary>State one method's translators share (a lambda's body is a child translator).</summary>
    private sealed class Shared(TraitSet traits, UnityMap unity, ICompilation comp)
    {
        public readonly TraitSet Traits = traits;
        public readonly UnityMap Unity = unity;
        public readonly ICompilation Comp = comp;
        public readonly List<string> Todos = new();
        public readonly HashSet<string> Used = new();
        /// <summary>Locals a lambda captures and someone may store: <c>Rc&lt;Cell&lt;T&gt;&gt;</c> (Lambdas.cs).</summary>
        public readonly HashSet<ILVariable> Cells = new();
        public int Labels, Temps, ScopeIds;
    }

    private readonly Shared _s;
    private readonly StringBuilder _sb = new();
    private readonly Dictionary<ILVariable, (string Name, Rt Ty)> _vars;
    private readonly Dictionary<BlockContainer, (string Label, bool Machine)> _containers = new();
    private int _indent = 1;
    private BlockContainer _body = null!;
    private Rt _ret;

    private TraitSet _traits => _s.Traits;
    private UnityMap _unity => _s.Unity;
    private ICompilation _comp => _s.Comp;

    /// <summary>Constructs that became <c>todo!</c>, in order.</summary>
    public List<string> Todos => _s.Todos;

    public Translator(TraitSet traits, UnityMap unity, ICompilation comp)
    {
        _s = new Shared(traits, unity, comp);
        _vars = new();
    }

    /// <summary>A lambda body's translator: the outer variables stay visible (captured).</summary>
    private Translator(Translator outer)
    {
        _s = outer._s;
        _vars = new(outer._vars);
    }

    /// <summary>The fn; with <paramref name="refuse"/>, its signature over one <c>todo!</c> (a body the emitter can't make exact).</summary>
    public string Translate(ILFunction fn, IMethod m, string header, string? refuse = null)
    {
        _body = (BlockContainer)fn.Body;
        _ret = RustTy.Of(m.ReturnType);
        foreach (var v in Captured(fn)) _s.Cells.Add(v);
        var ps = new List<string> { "cx: &mut C" };
        var body = new StringBuilder();
        foreach (var v in fn.Variables.Where(v => v.Kind == VariableKind.Parameter))
        {
            var name = Unique(v.Index < 0 ? "this" : v.Name ?? "p" + v.Index);
            var (decl, rt) = ParamType(v.Type);
            _vars[v] = (name, rt);
            ps.Add((v.Index < 0 || decl.StartsWith('&') ? "" : "mut ") + name + ": " + decl);
            if (_s.Cells.Contains(v)) body.AppendLine($"    let {name} = std::rc::Rc::new(std::cell::Cell::new({name}));");
        }
        var ret = _ret == Rt.Unit ? "" : " -> " + SafeName(_ret, m.ReturnType);
        var sig = $"pub fn {Names.EmittedFn(m)}<C: Cx>({string.Join(", ", ps)})" + ret;
        // the decompiler rebuilt the state machine's body: its leaves don't return the Task/IEnumerator,
        // and its parameters are the state machine's, so the stub takes the method's own
        if (fn.IsAsync || fn.IsIterator)
        {
            refuse ??= fn.IsAsync ? "async method" : "YieldReturn (iterator method)";
            var own = new List<string> { "cx: &mut C" };
            if (!m.IsStatic) own.Add("this: C::R");
            own.AddRange(m.Parameters.Select(p => ParamType(p.Type).Decl is var d && d.StartsWith('&') ? $"{Names.Ident(p.Name)}: {d}" : $"mut {Names.Ident(p.Name)}: {d}"));
            sig = $"pub fn {Names.EmittedFn(m)}<C: Cx>({string.Join(", ", own)})" + ret;
        }
        if (refuse is not null) return header + sig + " { " + Todo(refuse) + " }\n";
        DeclareLocals(fn, body);
        EmitContainer(_body);
        if (_ret != Rt.Unit && _ret != Rt.Unsupported && _ret != Rt.Never) Line("unreachable!()");
        return header + sig + " {\n" + body + _sb + "}\n";
    }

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
    /// A stack slot the ILAst types <c>object</c> (any O-typed value, a struct included): the type its
    /// stores agree on, or null to keep <c>object</c>.
    /// </summary>
    private static IType? StackSlotType(ILVariable v)
    {
        if (v.Kind != VariableKind.StackSlot || !v.Type.IsKnownType(KnownTypeCode.Object)) return null;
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

    private string Temp() => "t" + _s.Temps++;

    private void Line(string s) => _sb.Append(' ', _indent * 4).AppendLine(s);

    private string Todo(string construct)
    {
        Todos.Add(construct);
        return RExpr.Todo(construct).Code;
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

    private void EmitContainer(BlockContainer c)
    {
        var label = "'c" + _s.Labels++;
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
                Line($"{Write(u.Variable, Coerce.To(Expr(u.ResourceExpression), Rt.Ref))};");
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
}

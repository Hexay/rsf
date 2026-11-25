using ICSharpCode.Decompiler.IL;
using ICSharpCode.Decompiler.TypeSystem;

namespace Rsre.Emit;

/// <summary>
/// <c>using</c> / <c>try … finally</c>: the body in a labeled block, the finally code after it, then
/// the jump that left the body (DESIGN.md § Control flow). Exceptions aren't modelled: a vanilla throw panics.
/// </summary>
internal sealed partial class Translator
{
    private sealed record Scope(string Label, ILInstruction Body, string ExitVar, string? RetVar, List<ILInstruction> Exits);

    private readonly List<Scope> _scopes = new();
    private int _scopeIds;

    /// <summary>Emits a branch or leave; one that leaves an open scope's body goes through it.</summary>
    private void Jump(ILInstruction inst, string? retValue)
    {
        if (_scopes.Count > 0 && Leaves(inst, _scopes[^1]))
        {
            var s = _scopes[^1];
            s.Exits.Add(inst);
            var keep = retValue is not null && s.RetVar is not null ? $"{s.RetVar} = {retValue}; " : "";
            Line($"{{ {keep}{s.ExitVar} = {s.Exits.Count}; break {s.Label}; }}");
            return;
        }
        switch (inst)
        {
            case Branch br:
            {
                var c = (BlockContainer)br.TargetBlock.Parent!;
                var (label, machine) = _containers[c];
                Line(machine ? $"{{ {label[1..]}_bb = {br.TargetBlock.ChildIndex}; continue {label}; }}" : $"continue {label};");
                return;
            }
            case Leave lv when lv.TargetContainer == _body:
                Line(retValue is null ? "return;" : $"return {retValue};");
                return;
            case Leave lv:
                Line($"break {_containers[lv.TargetContainer].Label};");
                return;
        }
    }

    private static bool Leaves(ILInstruction jump, Scope s) => jump switch
    {
        Branch br => !br.TargetBlock.IsDescendantOf(s.Body),
        Leave lv => !lv.TargetContainer.IsDescendantOf(s.Body),
        _ => false,
    };

    private void EmitScoped(ILInstruction body, Action emitFinally)
    {
        var id = _scopeIds++;
        var s = new Scope($"'s{id}", body, $"exit{id}", _ret is Rt.Unit or Rt.Unsupported ? null : $"rv{id}", new List<ILInstruction>());
        Line($"let mut {s.ExitVar}: u32 = 0;");
        if (s.RetVar is not null) Line($"let mut {s.RetVar}: {RustTy.Name(_ret)} = {RustTy.Default(_ret)};");
        Line(s.Label + ": {");
        _scopes.Add(s);
        Indented(() => EmitStmt(body));
        _scopes.RemoveAt(_scopes.Count - 1);
        Line("}");
        emitFinally();
        if (s.Exits.Count == 0) return;
        Line($"match {s.ExitVar} {{");
        Indented(() =>
        {
            for (var k = 0; k < s.Exits.Count; k++)
            {
                var exit = s.Exits[k];
                var ret = exit is Leave { Value: not Nop } && s.RetVar is not null ? s.RetVar : null;
                Line($"{k + 1} => {{");
                Indented(() => Jump(exit, ret));
                Line("}");
            }
            Line("_ => {}");
        });
        Line("}");
    }

    private void EmitUsing(UsingInstruction u)
    {
        var (name, _) = Var(u.Variable);
        Line($"{name} = {Coerce.To(Expr(u.ResourceExpression), Rt.Ref)};");
        var t = u.Variable.Type;
        var dispose = t.GetDefinition()?.Methods.FirstOrDefault(m => m.Parameters.Count == 0 && !m.IsStatic && (m.Name == "Dispose" || m.Name.EndsWith(".Dispose", StringComparison.Ordinal)))
            ?? _comp.FindType(KnownTypeCode.IDisposable).GetMethods(m => m.Name == "Dispose").First();
        var call = Dispatch(dispose, IsValueType(t), ["this: Self::R"], "()");
        EmitScoped(u.Body, () => Line(IsValueType(t) ? $"cx.{call}({name});" : $"if {name} != C::null() {{ cx.{call}({name}); }}"));
    }
}

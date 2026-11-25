using ICSharpCode.Decompiler.IL;

namespace Rsre.Emit;

/// <summary><c>switch</c> statements and switch expressions as <c>match</c> over integer ranges.</summary>
internal sealed partial class Translator
{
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

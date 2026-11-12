using System.Text;

namespace Modscan;

/// Markdown tables for research/12-mod-compat.md; the doc quotes from this file, it is not the doc.
public static partial class Report
{
    public static string Markdown(List<ModRecord> mods, HookCatalog hooks, Summary s)
    {
        var sb = new StringBuilder();
        int n = s.OxidePlugins;
        sb.AppendLine($"# modscan tables ({n} Oxide plugins, {mods.Count - n} Harmony mods)\n");
        sb.AppendLine("## Counts\n");
        foreach (var (k, v) in s.Counts) sb.AppendLine($"- {k}: {v}");

        sb.AppendLine("\n## Coverage curves (greedy; items needed to fully cover X plugins)\n");
        sb.AppendLine("| set | total | 50% | 80% | 95% | 100% |\n|---|---|---|---|---|---|");
        foreach (var c in s.Curves)
            sb.AppendLine($"| {c.Name} | {c.TotalItems} | " + string.Join(" | ", c.Points.Select(p => $"{p.Items} ({p.Plugins})")) + " |");
        var game = s.Curves[0];
        sb.AppendLine($"\nGreedy admission order (game items): {string.Join(", ", game.Order)}");

        Table(sb, "Game types by plugins", s.Types["Game"], 60, n);
        Table(sb, "Game members by plugins", s.Members["Game"], 80, n);
        Table(sb, "Unity types by plugins", s.Types["Unity"], 30, n);
        Table(sb, "Unity members by plugins", s.Members["Unity"], 50, n);
        Table(sb, "Oxide types by plugins", s.Types["Oxide"], 30, n);
        Table(sb, "Oxide members by plugins", s.Members["Oxide"], 70, n);
        Table(sb, "BCL types by plugins", s.Types["Bcl"], 30, n);
        Table(sb, "Other library types by plugins", s.Types["Lib"], 15, n);
        Table(sb, "Hooks by plugins (note = category|opj sites)", s.Hooks, 80, n);
        Table(sb, "Game field writes", s.FieldWrites, 50, n);
        Table(sb, "Property sets (game + Unity)", s.PropertySets, 30, n);
        Table(sb, "ref/out on game/Unity fields", s.RefOutFields, 30, n);
        Table(sb, "Members inaccessible in vanilla (Oxide publicizes)", s.Inaccessible, 40, n);
        Table(sb, "Reflection targets on game/Unity types", s.ReflectionTargets, 40, n);

        sb.AppendLine("\n## Reflection APIs per plugin\n");
        foreach (var m in mods.Where(m => m.Group == "oxide" && (m.Reflection.Count > 0 || m.NonPublicFlags > 0)))
            sb.AppendLine($"- {m.Name}: nonpublic={m.NonPublicFlags}; " + string.Join("; ",
                m.Reflection.GroupBy(r => $"{r.Api.Split("::")[1]} → {r.Target ?? "?"}").Select(g => g.Count() > 1 ? $"{g.Key} ×{g.Count()}" : g.Key)));

        sb.AppendLine("\n## Harmony\n");
        sb.AppendLine("| group | mods | with patches | prefix/postfix only | patches | kinds | skip-prefix | __result | ref args | ___field | dynamic | missing on build | target layers |");
        sb.AppendLine("|---|---|---|---|---|---|---|---|---|---|---|---|---|");
        foreach (var g in s.Harmony.Groups)
            sb.AppendLine($"| {g.Group} | {g.Mods} | {g.ModsWithPatches} | {g.PrefixPostfixOnly} | {g.Patches} | {Dict(g.Kinds)} | {g.SkippingPrefixes} | {g.ResultWrites} | {g.RefArgPatches} | {g.PrivateFieldPatches} | {g.DynamicTargets} | {g.MissingTargets} | {Dict(g.TargetLayers)} |");
        sb.AppendLine($"\nTranspiler mods: {string.Join(", ", s.Harmony.TranspilerMods)}");
        sb.AppendLine($"\nTargets missing on this build: {string.Join("; ", s.Harmony.MissingTargets)}");
        Table(sb, "Most patched methods (refs = patches; note = kinds)", s.Harmony.Targets, 40, null);
        Table(sb, "Game types used by Harmony mods", s.Harmony.GameTypes, 30, null);

        sb.AppendLine("\n## Per mod\n");
        sb.AppendLine("| group | mod | loc | errors | game | unity | oxide | hooks | field writes | reflection | patches |");
        sb.AppendLine("|---|---|---|---|---|---|---|---|---|---|---|");
        foreach (var m in mods)
        {
            int L(Layer l) => m.Uses.Values.Count(u => u.Layer == l);
            sb.AppendLine($"| {m.Group} | {m.Name} | {m.Loc} | {m.Errors} {TopErrors(m)} | {L(Layer.Game)} | {L(Layer.Unity)} | {L(Layer.Oxide)} | {m.Hooks.Count} | " +
                $"{m.Uses.Values.Where(u => u.Layer == Layer.Game).Sum(u => u.FieldWrites)} | {m.Reflection.Count} | {m.Patches.Count} |");
        }
        return sb.ToString();
    }

    static string TopErrors(ModRecord m) =>
        m.ErrorCodes.Count == 0 ? "" : "(" + string.Join(" ", m.ErrorCodes.OrderByDescending(e => e.Value).Take(3).Select(e => $"{e.Key}×{e.Value}")) + ")";

    static string Dict(Dictionary<string, int> d) => string.Join(" ", d.OrderByDescending(x => x.Value).Select(x => $"{x.Key}:{x.Value}"));

    static void Table(StringBuilder sb, string title, List<Ranked> rows, int top, int? of)
    {
        sb.AppendLine($"\n## {title} ({rows.Count} distinct)\n");
        sb.AppendLine("| # | item | mods | refs | note |\n|---|---|---|---|---|");
        foreach (var (r, i) in rows.Take(top).Select((r, i) => (r, i)))
            sb.AppendLine($"| {i + 1} | `{r.Key}` | {r.Plugins}{(of is { } o ? $" ({100 * r.Plugins / o}%)" : "")} | {r.Refs} | {r.Note} |");
    }
}

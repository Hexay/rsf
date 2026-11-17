using System.Text;

namespace StandinGen;

/// members.tsv (every emitted member) and report.txt (counts, coverage, top-type drops, every drop with its reason).
static class Report
{
    static readonly string[] TopTypes =
    [
        "BasePlayer", "BaseNetworkable", "BaseEntity", "BaseCombatEntity", "Item", "ItemDefinition", "ItemManager",
        "ItemContainer", "PlayerInventory", "ConsoleSystem", "ConsoleSystem/Arg", "ServerMgr", "Network.Connection",
        "Network.Networkable", "Facepunch.Pool", "UnityEngine.Vector3", "UnityEngine.Quaternion", "UnityEngine.Transform",
        "UnityEngine.GameObject", "UnityEngine.Component", "UnityEngine.MonoBehaviour", "UnityEngine.Object",
        "UnityEngine.Time", "UnityEngine.Mathf", "UnityEngine.Debug",
    ];

    static bool Emitted(Item m) => m.Dropped == null && !m.Unit.Dropped;

    static string Category(string reason)
    {
        int i = reason.IndexOf(':');
        return i < 0 ? reason : reason[..i];
    }

    public static void WriteMembers(string path, IEnumerable<TypeUnit> all)
    {
        using var w = new StreamWriter(path);
        w.WriteLine("type\tkind\tname\tsignature\tstatus");
        foreach (var u in all.Where(u => !u.Dropped))
            foreach (var m in u.Members.Where(Emitted))
                w.WriteLine($"{u.Label}\t{m.MemberKind}\t{m.Name}\t{m.Sig}\t{m.Status}{(m.BodyError == null ? "" : "\t" + m.BodyError.ReplaceLineEndings(" "))}");
    }

    public static void Write(string path, IReadOnlyList<string> header, TypeSelection sel, List<TypeUnit> all, Compiler c)
    {
        var sb = new StringBuilder();
        foreach (var h in header) sb.AppendLine(h);
        foreach (var l in c.RoundLog) sb.AppendLine("  " + l);
        sb.AppendLine($"excluded assemblies: {string.Join(", ", TypeSelection.ExcludedAssemblies)}");

        var kept = all.Where(u => !u.Dropped).ToList();
        sb.AppendLine($"\ntypes: {kept.Count} emitted ({kept.Count(u => u.Included)} from included assemblies, {kept.Count(u => !u.Included)} closure), "
            + $"{all.Count - kept.Count} dropped, {all.Count(u => u.ForceAbstract)} made abstract, {sel.Duplicates.Count} duplicate names");
        var members = all.SelectMany(u => u.Members).ToList();
        foreach (var included in new[] { true, false })
        {
            var ms = members.Where(m => m.Unit.Included == included).ToList();
            var ok = ms.Where(Emitted).ToList();
            sb.AppendLine($"members ({(included ? "included" : "closure")}): {ok.Count} emitted "
                + $"(throw {ok.Count(m => m.Status == "throw")}, data {ok.Count(m => m.Status == "data")}, body {ok.Count(m => m.Status == "body")}, "
                + $"impl {ok.Count(m => m.Status == "impl")}), {ms.Count - ok.Count} dropped; "
                + $"{ms.Count(m => m.BodyError != null)} vanilla bodies/initializers fell back");
            foreach (var g in ms.Where(m => m.BodyError != null).GroupBy(m => m.BodyError![..m.BodyError!.IndexOf(':')]).OrderByDescending(g => g.Count()).Take(8))
                sb.AppendLine($"  {g.Count(),7}  fallback {g.Key}");
            foreach (var g in ms.Where(m => m.Dropped != null).GroupBy(m => Category(m.Dropped!)).OrderByDescending(g => g.Count()).Take(30))
                sb.AppendLine($"  {g.Count(),7}  {g.Key}");
        }

        sb.AppendLine("\nAssembly-CSharp coverage (emitted / mirrorable):");
        var ac = all.Where(u => u.Origin == "Assembly-CSharp").ToList();
        int acTypes = sel.Defs.Values.Count(d => TypeSelection.Asm(d) == "Assembly-CSharp" && sel.Classify(d.FullName) == Bucket.Emit);
        sb.AppendLine($"  types   {ac.Count(u => !u.Dropped),7} / {acTypes,7}  {Pct(ac.Count(u => !u.Dropped), acTypes)}");
        foreach (var (label, kinds) in new[] { ("methods", new[] { "method", "operator", "conversion" }), ("ctors", ["ctor"]),
                     ("fields", ["field", "const", "enum"]), ("props", ["property", "indexer"]), ("events", ["event"]) })
        {
            var ms = ac.SelectMany(u => u.Members).Where(m => kinds.Contains(m.MemberKind)).ToList();
            sb.AppendLine($"  {label,-7} {ms.Count(Emitted),7} / {ms.Count,7}  {Pct(ms.Count(Emitted), ms.Count)}");
        }

        sb.AppendLine("\ntop types (drops listed):");
        var byKey = all.ToDictionary(u => u.Key);
        var tops = TopTypes.Select(k => byKey.GetValueOrDefault(k)).OfType<TypeUnit>()
            .Concat(all.Where(u => u.Key.StartsWith("ConVar.") && u.Parent == null)).ToList();
        foreach (var k in TopTypes.Where(k => !byKey.ContainsKey(k))) sb.AppendLine($"  {k}: NOT SELECTED");
        foreach (var u in tops)
        {
            var drops = u.Members.Where(m => m.Dropped != null).ToList();
            sb.AppendLine($"  {u.Label}: {(u.Dropped ? "DROPPED " + u.Self.Dropped : $"{u.Members.Count(Emitted)} members, {drops.Count} dropped")}");
            foreach (var m in drops) sb.AppendLine($"    {m.MemberKind} {m.Name} {m.Sig}: {m.Dropped}");
            foreach (var n in u.Notes) sb.AppendLine($"    note: {n}");
        }

        Section(sb, "unresolved compile errors", c.Unresolved);
        Section(sb, "duplicate type names (first wins)", sel.Duplicates);
        Section(sb, "notes", all.SelectMany(u => u.Notes.Select(n => $"{u.Label}: {n}")));
        Section(sb, "dropped types", all.Where(u => u.Self.Dropped != null).Select(u => $"{u.Label}\t{u.Self.Dropped}"));
        Section(sb, "dropped base types", all.SelectMany(u => u.Bases).Where(b => b.Dropped != null)
            .Select(b => $"{b.Unit.Label}\t{b.MemberKind} {b.Name}\t{b.Dropped}"));
        Section(sb, "dropped members", members.Where(m => m.Dropped != null)
            .Select(m => $"{m.Unit.Label}\t{(m.Unit.Included ? "included" : "closure")}\t{m.MemberKind}\t{m.Name}\t{m.Sig}\t{m.Dropped}"));
        File.WriteAllText(path, sb.ToString());
    }

    static string Pct(int a, int b) => b == 0 ? "-" : $"{100.0 * a / b:F1}%";

    static void Section(StringBuilder sb, string title, IEnumerable<string> lines)
    {
        var list = lines.ToList();
        sb.AppendLine($"\n== {title} ({list.Count})");
        foreach (var l in list) sb.AppendLine(l);
    }
}

using System.Text.Json;
using System.Text.RegularExpressions;

namespace Rsre;

/// <summary><c>rsre xref &lt;build&gt; &lt;query&gt; [arg] [--json]</c>.</summary>
internal static class XrefCommand
{
    public const string Usage = "rsre xref <build> callers|callees <Type::Method[(Params)]> | reads|writes <Type::field> | subclasses <Type> | strings <regex> | convars | rpcs | ctor-values | save-map | param-names | return-values | lost-nulls <keys.tsv> | reaches <Type::member> | reaches-names <file> | reads-by <file> | enum-paths <file>  [--json]";

    private static readonly JsonSerializerOptions Json = new() { WriteIndented = true };

    public static int Run(BuildIndex index, Options opts)
    {
        var query = opts.Positional(1);
        Func<LoadedBuild, List<IRow>> run = query switch
        {
            "callers" => b => Xref.Callers(b, MemberQuery.Parse(opts.Positional(2))),
            "callees" => b => Xref.Callees(b, MemberQuery.Parse(opts.Positional(2))),
            "reads" => b => Xref.FieldAccess(b, MemberQuery.Parse(opts.Positional(2)), writes: false),
            "writes" => b => Xref.FieldAccess(b, MemberQuery.Parse(opts.Positional(2)), writes: true),
            "subclasses" => b => Xref.Subclasses(b, opts.Positional(2)),
            "strings" => b => Xref.Strings(b, new Regex(opts.Positional(2))),
            "convars" => Convars.All,
            "rpcs" => Rpcs.All,
            "ctor-values" => CtorValues.All,
            "save-map" => SaveMap.All,
            "param-names" => ParamNames.All,
            "return-values" => ReturnValues.All,
            "lost-nulls" => b => LostNulls.All(b, File.ReadLines(opts.Positional(2))),
            "reaches" => b => Reaches.Of(b, opts.Positional(2)),
            "reaches-names" => b => Reaches.Names(b, File.ReadLines(opts.Positional(2))),
            "reads-by" => b => ReadsBy.All(b, File.ReadLines(opts.Positional(2))),
            "enum-paths" => b => EnumPaths.All(b, opts.Positional(2)),
            _ => throw new ArgumentException(Usage),
        };

        using var build = LoadedBuild.Open(index);
        var rows = run(build);
        if (opts.Flag("--json"))
            Console.WriteLine(JsonSerializer.Serialize(rows.Cast<object>().ToList(), Json));
        else
            Print(query, rows);
        return 0;
    }

    private static void Print(string query, List<IRow> rows)
    {
        foreach (var row in rows) Console.WriteLine(row.Text());
        Console.WriteLine($"-- {rows.Count} {query} rows{Summary(rows)}");
    }

    private static string Summary(List<IRow> rows) => rows switch
    {
        _ when rows.All(r => r is RpcRow) && rows.Count > 0 =>
            $"; {rows.Cast<RpcRow>().Count(r => r.Dispatched)} hash-verified against OnRpcMessage, {rows.Cast<RpcRow>().Count(r => r.Guards.Length == 0)} unguarded",
        _ when rows.All(r => r is ConvarRow) && rows.Count > 0 =>
            $"; {rows.Cast<ConvarRow>().Count(r => r.InConsoleGen)} registered in ConsoleGen, {rows.Cast<ConvarRow>().Count(r => r.Kind == "command")} commands",
        _ => "",
    };
}

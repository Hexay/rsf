using System.Text.Json;
using Mono.Cecil;
using Mono.Cecil.Cil;

namespace Rsre.StepTrace;

/// <summary>
/// <c>rsre steptrace &lt;build&gt; &lt;Type::Method key&gt; [--depth N] [--to DIR]</c>: the method (and its callees
/// N calls deep, inside the build's assemblies) rewritten to log every store and return
/// (<see cref="StoreRewriter"/>), into an overlay Managed dir mono-oracle loads (<c>RSF_MONO_MANAGED</c>).
/// Writes <c>DIR/managed/</c>, <c>DIR/sites.json</c> (site → method, IL offset, C# line) and
/// <c>DIR/src/</c> (each traced method's decompiled text, for the report). docs/oracle/STEPDIFF.md.
/// </summary>
internal static class StepTraceCommand
{
    private const string Rewritten = "rewritten.txt";

    public static int Run(BuildIndex index, string outRoot, Options opts)
    {
        var query = opts.Positional(1);
        var depth = int.Parse(opts.Value("--depth") ?? "0", System.Globalization.CultureInfo.InvariantCulture);
        var dir = opts.Value("--to") ?? Path.Combine(Path.GetDirectoryName(outRoot.TrimEnd('/'))!, "stepdiff", index.Build);
        var entry = Pick(index, query);
        if (entry is null) return 1;

        var resolver = new DefaultAssemblyResolver();
        resolver.AddSearchDirectory(index.ManagedDir);
        var root = (MethodDefinition)resolver.Resolve(AssemblyNameReference.Parse(entry.Assembly)).MainModule.LookupToken(entry.Token);
        var methods = Reach(root, depth, index.Assemblies.ToHashSet());

        var rewriter = new StoreRewriter();
        var spawns = new SpawnStubs();
        foreach (var m in methods)
        {
            spawns.Rewrite(m);
            rewriter.Rewrite(m, MethodIndexer.Key(m));
        }
        var managed = Path.Combine(dir, "managed");
        var modules = methods.Select(m => m.Module).Distinct().ToList();
        Overlay(index.ManagedDir, managed, modules.Select(m => m.Assembly.Name.Name + ".dll").ToHashSet());
        foreach (var module in modules) module.Write(Path.Combine(managed, module.Assembly.Name.Name + ".dll"));

        var sites = Lines(index, methods, rewriter.Sites, Path.Combine(dir, "src"));
        File.WriteAllText(Path.Combine(dir, "sites.json"), JsonSerializer.Serialize(sites, new JsonSerializerOptions { WriteIndented = true }));
        Console.WriteLine($"steptrace: {entry.Key} + {methods.Count - 1} callees (depth {depth}), {rewriter.Sites.Count} sites, {spawns.Replaced} spawn calls stubbed, {modules.Count} assemblies → {managed}");
        return 0;
    }

    private static MethodEntry? Pick(BuildIndex index, string query)
    {
        var exact = index.Methods.FirstOrDefault(m => m.Key == query);
        if (exact is not null) return exact;
        var hits = index.Methods.Where(m => !m.Generated && m.Key.Contains(query, StringComparison.Ordinal)).Take(6).ToList();
        if (hits.Count == 1) return hits[0];
        Console.Error.WriteLine(hits.Count == 0 ? "no method key contains " + query : "ambiguous; give the full key:\n  " + string.Join("\n  ", hits.Select(h => h.Key)));
        return null;
    }

    /// <summary>The root and the bodied methods it calls, breadth-first to <paramref name="depth"/>, inside <paramref name="assemblies"/>.</summary>
    private static List<MethodDefinition> Reach(MethodDefinition root, int depth, HashSet<string> assemblies)
    {
        var seen = new HashSet<MethodDefinition> { root };
        var order = new List<MethodDefinition> { root };
        var frontier = new List<MethodDefinition> { root };
        for (var d = 0; d < depth; d++)
        {
            var next = new List<MethodDefinition>();
            foreach (var m in frontier)
                foreach (var i in m.Body.Instructions)
                {
                    if (i.OpCode.Code is not (Code.Call or Code.Callvirt or Code.Newobj) || i.Operand is not MethodReference r) continue;
                    var def = LoadedBuild.TryResolve(r);
                    if (def is not { HasBody: true } || def.HasGenericParameters || !assemblies.Contains(def.Module.Assembly.Name.Name) || !seen.Add(def)) continue;
                    order.Add(def);
                    next.Add(def);
                }
            frontier = next;
        }
        return order;
    }

    /// <summary>The install's Managed files copied into <paramref name="managed"/> where missing or rewritten by an earlier run.</summary>
    private static void Overlay(string from, string managed, HashSet<string> writing)
    {
        Directory.CreateDirectory(managed);
        var list = Path.Combine(managed, Rewritten);
        var stale = File.Exists(list) ? File.ReadAllLines(list).ToHashSet() : new HashSet<string>();
        foreach (var src in Directory.GetFiles(from))
        {
            var name = Path.GetFileName(src);
            var dst = Path.Combine(managed, name);
            if (!writing.Contains(name) && (stale.Contains(name) || !File.Exists(dst))) File.Copy(src, dst, true);
        }
        File.WriteAllLines(list, writing.Order());
    }

    private static List<object> Lines(BuildIndex index, List<MethodDefinition> methods, List<Site> sites, string src)
    {
        Directory.CreateDirectory(src);
        var lines = new Dictionary<string, StepLines>();
        foreach (var g in methods.GroupBy(m => m.Module.Assembly.Name.Name))
        {
            var decompiler = StepLines.DecompilerFor(Path.Combine(index.ManagedDir, g.Key + ".dll"));
            foreach (var m in g)
            {
                var key = MethodIndexer.Key(m);
                var l = StepLines.Of(decompiler, m.MetadataToken.ToInt32());
                lines[key] = l;
                File.WriteAllLines(Path.Combine(src, FileName(key)), l.Text);
            }
        }
        return sites.Select(s =>
        {
            var l = lines[s.Method];
            var line = l.LineAt(s.IlOffset);
            return (object)new { id = s.Id, method = s.Method, il = s.IlOffset, kind = s.Kind, target = s.Target, type = s.Type, log = s.Log, line, text = l.LineText(line), src = FileName(s.Method) };
        }).ToList();
    }

    private static string FileName(string key) =>
        string.Concat(key.Select(c => char.IsLetterOrDigit(c) || c is '.' or '_' ? c : '_')) is var n && n.Length > 120 ? n[..120] + ".cs" : n + ".cs";
}

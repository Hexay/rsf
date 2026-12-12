using System.Text;
using System.Text.Json;
using ICSharpCode.Decompiler;
using ICSharpCode.Decompiler.IL;
using ICSharpCode.Decompiler.TypeSystem;

namespace Rsre.Emit;

/// <summary>One emitted method's outcome (report.json).</summary>
internal sealed record EmitRow(string Key, string Tag, string Fn, int Lines, List<string> Todos, string? Error);

/// <summary><c>rsre emit</c>: vanilla method bodies → Rust over generated accessor traits (README.md § emit).</summary>
internal static class EmitCommand
{
    public static int Run(BuildIndex index, string repo, Options opts)
    {
        var targets = Targets(index, repo, opts, out var errors);
        foreach (var e in errors) Console.Error.WriteLine(e);
        if (targets.Count == 0) { Console.Error.WriteLine("emit: no methods"); return 1; }
        var loader = new IlAstLoader(index.ManagedDir);
        if (opts.Flag("--ilast")) return DumpIlAst(loader, targets);

        var outDir = opts.Value("--to") ?? Path.Combine(repo, "out", "emit", opts.Value("--crate") ?? "adhoc");
        Directory.CreateDirectory(outDir);
        var unity = new UnityMap(index, repo);
        var traits = new TraitSet();
        var floats = new FloatLocals(index.ManagedDir);
        var alias = new FieldAlias(index.ManagedDir);
        var code = new StringBuilder();
        var table = new StringBuilder();
        var rows = new List<EmitRow>();
        var fns = new HashSet<string>();
        var progress = Environment.GetEnvironmentVariable("RSRE_EMIT_PROGRESS") is { } p && int.TryParse(p, out var every) ? every : 0;
        var byKey = index.Methods.Where(e => !e.Generated).GroupBy(e => e.Key).ToDictionary(g => g.Key, g => g.First());
        var queued = targets.Select(t => t.Key).ToHashSet();
        bool EmitsHelper(IMethod h) => UnityMap.Key(h) is var k && byKey.ContainsKey(k) && !unity.Ports(k);
        for (var ti = 0; ti < targets.Count; ti++)
        {
            var t = targets[ti];
            if (progress > 0 && rows.Count % progress == 0) Console.Error.WriteLine($"emit: {rows.Count}/{targets.Count} {t.Key}");
            var tag = TagOf(t);
            // one Unity math per method: callers reach rsf-unity's port through the map
            if (unity.Ports(t.Key))
            {
                rows.Add(new EmitRow(t.Key, tag, "", 0, new List<string>(), "rsf-unity ports it: not emitted"));
                continue;
            }
            try
            {
                var fn = loader.Load(t.Assembly, t.Token);
                var m = loader.Method(t.Assembly, t.Token);
                if (!fns.Add(Names.EmittedFn(m))) continue;
                var tr = new Translator(traits, unity, loader.TypeSystem(t.Assembly), EmitsHelper, alias);
                var lost = floats.Inlined(t.Assembly, t.Token, fn);
                if (lost.Count > 0)
                {
                    fn = loader.Load(t.Assembly, t.Token, lost.ToHashSet(), out var dropped);
                    lost = dropped;
                }
                var header = $"/// emit: {tag} — `{t.Key}` (IL hash {t.Hash})\n";
                var refuse = lost.Count > 0 ? "f32 local inlined by the decompiler (its store rounds): " + string.Join(", ", lost.Select(i => "V_" + i)) : null;
                var body = tr.Translate(fn, m, header, refuse);
                code.AppendLine(body);
                rows.Add(new EmitRow(t.Key, tag, Names.EmittedFn(m), body.Count(c => c == '\n'), tr.Todos, null));
                table.AppendLine(TableRow(tag, m));
                foreach (var h in tr.Helpers)
                    if (queued.Add(UnityMap.Key(h))) targets.Add(byKey[UnityMap.Key(h)]);
            }
            catch (Exception ex) when (ex is not OutOfMemoryException)
            {
                rows.Add(new EmitRow(t.Key, tag, "", 0, new List<string>(), ex.GetType().Name + ": " + ex.Message));
            }
        }
        var bind = opts.Value("--bind") is { } dir ? new Binding(Path.Combine(repo, dir), opts.Value("--bind-type") ?? throw new ArgumentException("--bind needs --bind-type"), ConvarDefaults.Load(repo, index.Build)) : null;
        Write(outDir, code, table, traits, rows, unity, bind);
        PrintSummary(rows, outDir);
        return 0;
    }

    private static string TagOf(MethodEntry t)
    {
        var (name, _) = TagResolver.ParseKey(t.Key);
        var type = t.Type.Replace('/', '.');
        return type + "." + name;
    }

    /// <summary><c>row!("T.M", emit_fn, this|static, (p: ty, …));</c> — the binding's <c>emit_table!</c> macro decides how to call it.</summary>
    private static string TableRow(string tag, IMethod m)
    {
        var ps = string.Join(", ", m.Parameters.Select((p, i) => $"a{i} {Names.Str(p.Name)}: {ArgTy(p.Type)}"));
        var runnable = m.Parameters.All(p => ArgTy(p.Type) is var k && !k.StartsWith("Unsupported", StringComparison.Ordinal) && !k.StartsWith("ByRef", StringComparison.Ordinal))
            && RustTy.Of(m.ReturnType) is var ret && (ret is Rt.Unit or Rt.F64 || Decodable(ret));
        var kind = !runnable ? "unrunnable" : m.IsStatic ? "static" : "this";
        return $"    {Names.Str(tag)} => {Names.EmittedFn(m)}, {kind}, ({ps});";
    }

    /// <summary>A value the vector harness decodes as an arg and records as a return (its `kinds`).</summary>
    private static bool Decodable(Rt rt) => rt is Rt.Ref or Rt.Bool or Rt.F32 or Rt.Vec3 or Rt.Quat || RustTy.IsInt(rt);

    /// <summary>A reference arg the harness decodes as a value, not a net id: its own kind.</summary>
    private static readonly Dictionary<string, string> ValueRefs = new() { ["HitInfo"] = "Hit", ["BaseNetworkable.SaveInfo"] = "Save", ["BaseNetworkable+SaveInfo"] = "Save" };

    /// <summary>A <c>float?</c> param (`countdownLength`): the harness's `OptF32` kind; not a return.</summary>
    private const Rt OptF32 = Rt.Opt | Rt.F32;

    /// <summary>A <c>ref</c>/<c>out</c> param is its element's kind plus <c>out</c>: the harness passes <c>&amp;mut</c> its decoded entry value.</summary>
    private static string ArgTy(IType t) => t is ByReferenceType br ? (ArgTy(br.ElementType) is var e && e is not ("Unsupported" or "OptF32") ? e + " out" : "ByRef")
        : ValueRefs.TryGetValue(t.FullName, out var k) ? k
        : RustTy.Of(t) == OptF32 ? "OptF32"
        : RustTy.Of(t) is var rt && Decodable(rt) ? rt.ToString() : "Unsupported";

    /// <summary>The value types emitted code names (DESIGN.md § Values).</summary>
    public const string ValueImports = "#[allow(unused_imports)] use rsf_physics::{Vec3, Quat};\n#[allow(unused_imports)] use rsf_unity::unity::{Vec2, Ray, Bounds, Matrix4x4, Vec4, Color};\n";

    private static void Write(string outDir, StringBuilder code, StringBuilder table, TraitSet traits, List<EmitRow> rows, UnityMap unity, Binding? bind)
    {
        // included with `include!` (no inner attributes): the including `mod` carries the allows (rsf_emit::ALLOWS)
        var head = "// @generated by `rsre emit` from the build's IL (decompiler ILAst): never edit, regenerate (research/emit/DESIGN.md § Committed).\n" +
                   "use super::traits::*;\n#[allow(unused_imports)] use rsf_emit::Core;\n" + ValueImports + "\n";
        File.WriteAllText(Path.Combine(outDir, "emitted.rs"), head + code);
        File.WriteAllText(Path.Combine(outDir, "traits.rs"), traits.Render());
        if (bind is not null)
        {
            var clean = rows.Where(r => r.Error is null && r.Todos.Count == 0).Select(r => r.Fn).ToHashSet(StringComparer.Ordinal);
            File.WriteAllText(Path.Combine(outDir, "defaults.rs"), bind.Defaults(traits, clean));
            File.WriteAllText(Path.Combine(outDir, "proto_bind.rs"), bind.Proto(traits));
            File.WriteAllText(Path.Combine(outDir, "field_bind.rs"), bind.Fields(traits, clean));
            File.WriteAllText(Path.Combine(outDir, "hand_fields.rs"), bind.HandFields(traits, clean));
            Console.WriteLine($"routed {FieldBind.Routed} call members to their emitted bodies");
        }
        File.WriteAllText(Path.Combine(outDir, "table.rs"), "// @generated by `rsre emit`: vanilla fn → emitted fn, for a binding's `emit_table!`.\nemit_table! {\n" + table + "}\n");
        var json = new JsonSerializerOptions { WriteIndented = true };
        var effort = bind?.Effort(traits);
        File.WriteAllText(Path.Combine(outDir, "report.json"), JsonSerializer.Serialize(new { unity_fns = unity.Count, traits = traits.TraitNames.Count(), members = traits.Items.Count(), binding = effort, rows }, json));
        if (effort is not null)
            foreach (var (t, n) in effort) Console.WriteLine($"  bound {t}: {n.Bound}/{n.Members} members");
    }

    private static void PrintSummary(List<EmitRow> rows, string outDir)
    {
        var ok = rows.Count(r => r.Error is null);
        var clean = rows.Count(r => r.Error is null && r.Todos.Count == 0);
        Console.WriteLine($"emit: {rows.Count} methods, {ok} translated, {clean} without todo! ({100.0 * clean / Math.Max(1, rows.Count):F1}%), {rows.Count - ok} failed");
        Console.WriteLine("top constructs (methods):");
        var top = rows.SelectMany(r => r.Todos.Select(Bucket).Distinct()).GroupBy(x => x).OrderByDescending(g => g.Count()).Take(25);
        foreach (var g in top) Console.WriteLine($"  {g.Count(),4}  {g.Key}");
        foreach (var r in rows.Where(r => r.Error is not null).Take(10)) Console.WriteLine($"  FAILED {r.Tag}: {r.Error}");
        Console.WriteLine("-> " + outDir);
    }

    private static string Bucket(string todo) => todo.Length > 90 ? todo[..90] : todo;

    private static int DumpIlAst(IlAstLoader loader, List<MethodEntry> targets)
    {
        foreach (var t in targets)
        {
            var f = loader.Load(t.Assembly, t.Token);
            var o = new PlainTextOutput();
            f.WriteTo(o, new ILAstWritingOptions { UseFieldSugar = true, UseLogicOperationSugar = true });
            Console.WriteLine("// " + t.Key);
            Console.WriteLine(o.ToString());
        }
        return 0;
    }

    /// <summary>Positional <c>Type.Method[(hints)]</c> args (port-tag spelling), plus every method a tag under <c>--crate</c> resolves to.</summary>
    private static List<MethodEntry> Targets(BuildIndex index, string repo, Options opts, out List<string> errors)
    {
        errors = new List<string>();
        var resolver = new TagResolver(index);
        var tags = new List<PortTag>();
        for (var i = 1; opts.PositionalOrNull(i) is { } arg; i++)
            tags.Add(PortTags.Parse("/// port: " + arg, "<arg>", i) ?? throw new ArgumentException("not a Type.Method: " + arg));
        if (opts.Value("--crate") is { } crate)
        {
            var prefix = "crates/" + crate + "/";
            tags.AddRange(PortTags.Scan(repo).Where(t => t.File.StartsWith(prefix, StringComparison.Ordinal)));
        }
        var seen = new HashSet<string>();
        var list = new List<MethodEntry>();
        if (opts.Value("--keys") is { } keysFile)
        {
            var byKey = index.Methods.Where(m => !m.Generated).GroupBy(m => m.Key).ToDictionary(g => g.Key, g => g.First());
            foreach (var k in File.ReadLines(keysFile).Select(l => l.Trim()).Where(l => l.Length > 0))
                if (!byKey.TryGetValue(k, out var m)) errors.Add($"{keysFile}: no such method key {k}");
                else if (seen.Add(m.Key)) list.Add(m);
        }
        foreach (var r in tags.Select(resolver.Resolve))
        {
            if (!r.Ok) { errors.Add($"{r.Tag.Where} {r.Tag.Tag}: {r.Error}"); continue; }
            foreach (var m in r.Methods.Where(m => !m.Generated && seen.Add(m.Key))) list.Add(m);
        }
        return list;
    }
}

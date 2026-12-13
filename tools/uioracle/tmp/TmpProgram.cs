using Mono.Cecil;
using UiOracle;

if (args.Length == 0) return Usage();
var rest = new Args(args.Skip(1));
try
{
    switch (args[0])
    {
        case "gen": return TmpGen.Run(rest);
        case "run":
            // Before any Unity type is touched: the JIT resolves them through this.
            Overlay.Install(Install.Managed(rest), "overlay-tmp");
            return TmpRunner.Run(rest);
        case "synth": return TmpSynth.Run(rest);
        case "sig": return Sig(Install.Managed(rest), rest.Positional(0));
        case "chars": return TmpChars.Run(rest);
        default: return Usage();
    }
}
catch (Exception e) when (e is FileNotFoundException or DirectoryNotFoundException or ArgumentException)
{
    Console.Error.WriteLine("tmporacle: " + e.Message);
    return 2;
}

static int Usage()
{
    Console.Error.WriteLine("""
        tmporacle <command> [--managed <dir> | --build <id>]     (docs/client/UI-PORT.md § TextMeshPro)
          gen --seed <n> --count <n> [--font <stem>,…] [--level <n>] [--max-words <n>] [--rust] [--out <file>]   seeded text scenarios (JSONL); --rust: under a Rust.UI text
          run <scenarios.jsonl> [--out <vectors.jsonl>]    the install's Unity.TextMeshPro.dll lays each scenario out
          synth --seed <n> --out <font.json>               a synthetic font table (ours, trackable)
          chars <out.bin>                                  this runtime's `char` categories and case maps (crates/rsf-tmp/data/chars.bin)
          sig <Type>                                 every InternalCall of a Unity type, any module, full signature
        """);
    return 2;
}

/// The extern methods of a type across the install's UnityEngine modules (what a stand-in must match).
static int Sig(string managed, string type)
{
    foreach (var dll in Directory.GetFiles(managed, "UnityEngine.*.dll").Order())
    {
        using var asm = AssemblyDefinition.ReadAssembly(dll);
        var types = new Stack<TypeDefinition>(asm.MainModule.Types);
        while (types.Count > 0)
        {
            var t = types.Pop();
            foreach (var n in t.NestedTypes) types.Push(n);
            if (t.FullName != type && t.Name != type) continue;
            foreach (var m in t.Methods.Where(m => !m.HasBody && !m.IsAbstract && !m.IsRuntime))
                Console.WriteLine($"{m.ReturnType.Name} {t.FullName.Replace('.', '_').Replace('/', '_')}__{m.Name}({(m.HasThis ? "this, " : "")}{string.Join(", ", m.Parameters.Select(p => p.ParameterType.Name + " " + p.Name))})");
        }
    }
    return 0;
}

internal sealed class Args(IEnumerable<string> raw)
{
    readonly List<string> _raw = raw.ToList();
    static readonly HashSet<string> Flags = ["--trace", "--rust"];

    public string? Value(string name)
    {
        int i = _raw.IndexOf(name);
        return i >= 0 && i + 1 < _raw.Count ? _raw[i + 1] : null;
    }

    public bool Flag(string name) => _raw.Contains(name);

    public string Positional(int n)
    {
        var pos = new List<string>();
        for (int i = 0; i < _raw.Count; i++)
        {
            if (!_raw[i].StartsWith("--")) pos.Add(_raw[i]);
            else if (!Flags.Contains(_raw[i])) i++;
        }
        return n < pos.Count ? pos[n] : throw new ArgumentException("missing argument " + (n + 1));
    }
}

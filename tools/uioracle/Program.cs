using UiOracle;

if (args.Length == 0) return Usage();
var rest = new Args(args.Skip(1));
try
{
    switch (args[0])
    {
        case "refs": return Refs.Run(Install.Dll(rest, rest.Value("--dll") ?? "Facepunch.Flexbox"), rest);
        case "il": return Refs.Il(Install.Dll(rest, rest.Value("--dll") ?? "Facepunch.Flexbox"), rest.Positional(0));
        case "gen": return Gen.Run(rest);
        case "run": return Runner.Run(Install.Dll(rest, "Facepunch.Flexbox"), rest);
        case "cover": return Cover.Run(Install.Dll(rest, "Facepunch.Flexbox"), rest.Positional(0));
        case "mathcheck": return MathCheck.Run(Install.Dll(rest, "UnityEngine.CoreModule"));
        default: return Usage();
    }
}
catch (Exception e) when (e is FileNotFoundException or DirectoryNotFoundException or ArgumentException)
{
    Console.Error.WriteLine("uioracle: " + e.Message);
    return 2;
}

static int Usage()
{
    Console.Error.WriteLine("""
        uioracle <command> [--managed <dir> | --build <id>]     (research/client/exp-ui-transpile.md § Oracle)
          refs [--dll <name>] [--methods] [--surface <Type,…>]  external members per method; pure / transform / glue
          il <Type::Method> [--dll <name>]                       a method's IL (the decompile hides neg, conv, ldloca order)
          gen --seed <n> --count <n> [--out <file>]              seeded flex scenarios (JSONL)
          run <scenarios.jsonl> [--out <vectors.jsonl>]          the install's Facepunch.Flexbox lays each out; rects as float bits
          cover <vectors.jsonl>                                  serialized fields / enum values of the DLL no scenario sets
          mathcheck                                              the shim's Mathf against the install's
        """);
    return 2;
}

internal sealed class Args(IEnumerable<string> raw)
{
    readonly List<string> _raw = raw.ToList();
    static readonly HashSet<string> Flags = ["--methods"];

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

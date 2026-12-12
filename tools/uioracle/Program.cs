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
        case "run":
            // Before any Unity type is touched: the JIT resolves them through this.
            Overlay.Install(Install.Managed(rest));
            return Runner.Run(rest);
        case "cover": return Cover.Run(Install.Managed(rest), rest.Positional(0));
        case "overlay": return Overlay.List(Install.Managed(rest));
        case "icalls": return Overlay.Icalls(Install.Managed(rest), rest.Positional(0));
        case "ported": return Ported.Run(Install.Managed(rest), rest.Positionals(), rest.Flag("--unresolved"));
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
        uioracle <command> [--managed <dir> | --build <id>]     (docs/client/UI-PORT.md)
          refs [--dll <name>] [--methods] [--surface <Type,…>]  external members per method; pure / transform / glue
          il <Type::Method> [--dll <name>]                       a method's IL (the decompile hides neg, conv, ldloca order)
          gen --kind flex|ugui|rustui|scaler --seed <n> --count <n> [--out <file>]   seeded scenarios (JSONL)
          run <scenarios.jsonl> [--out <vectors.jsonl>]          the install's own DLLs run each scenario; results as float bits
          cover <vectors.jsonl>                                  serialized fields / enum values of the DLL no scenario sets
          overlay                                                (re)build the icall overlay, list the modelled icalls
          icalls <Type>                                          the stand-in signature of each InternalCall of a Unity type
          ported <crate src dir>… [--unresolved]                 per UI DLL: methods with a body, `/// port:` tags naming one
        """);
    return 2;
}

internal sealed class Args(IEnumerable<string> raw)
{
    readonly List<string> _raw = raw.ToList();
    static readonly HashSet<string> Flags = ["--methods", "--trace", "--unresolved"];

    public string? Value(string name)
    {
        int i = _raw.IndexOf(name);
        return i >= 0 && i + 1 < _raw.Count ? _raw[i + 1] : null;
    }

    public bool Flag(string name) => _raw.Contains(name);

    public List<string> Positionals()
    {
        var pos = new List<string>();
        for (int i = 0; i < _raw.Count; i++)
        {
            if (!_raw[i].StartsWith("--")) pos.Add(_raw[i]);
            else if (!Flags.Contains(_raw[i])) i++;
        }
        return pos;
    }

    public string Positional(int n) => Positionals() is var pos && n < pos.Count ? pos[n] : throw new ArgumentException("missing argument " + (n + 1));
}

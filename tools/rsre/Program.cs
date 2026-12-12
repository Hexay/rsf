namespace Rsre;

/// <summary>CLI entry. Usage: README.md.</summary>
internal static class Program
{
    private const string Usage = """
        rsre snapshot <server-or-archive-dir> [--build <id>] [--no-source] [--client-only] [--out <dir>] [--ilspycmd <path>]
        rsre layouts <server-or-archive-dir> [--build <id>] [--to <dir>]
        rsre diff <old-build> <new-build> [--type <prefix>] [--generated] [--list] [--out <dir>]
        rsre show <build> <key-substring> [--il] [--client] [--out <dir>]
        rsre xref <build> <query> [arg] [--json] [--client] [--out <dir>]
        rsre ledger <build> [--since <old-build>] [--repo <path>] [--types] [--report <path>] [--out <dir>]
        rsre surface <build> [--check] [--repo <path>] [--out <dir>]
        rsre packet <build> <system|Type.Method|all> [--systems <toml>] [--repo <path>] [--out <dir>]
        rsre census <build> <census.json> [--systems <toml>] [--repo <path>] [--out <dir>]
        rsre queue <build> [<system|Type.Method>] [--ready] [--top <n>] [--census <json>] [--systems <toml>] [--repo <path>]
        rsre emit <build> [<Type.Method>…] [--crate <name>] [--to <dir>] [--bind <dir> --bind-type <ty>] [--ilast] [--repo <path>]
        rsre steptrace <build> <Type::Method key> [--depth <n>] [--to <dir>]
        """;

    public static int Main(string[] args)
    {
        if (args.Length < 2) { Console.Error.WriteLine(Usage); return 2; }
        var opts = Options.Parse(args.Skip(1).ToArray());
        var outRoot = opts.Value("--out") ?? Path.Combine(RepoRoot(), "out", "decomp");
        var repo = opts.Value("--repo") ?? RepoRoot();
        try
        {
            return args[0] switch
            {
                "snapshot" => Snapshot.Run(opts.Positional(0), opts.Value("--build"), outRoot, !opts.Flag("--no-source"),
                    opts.Value("--ilspycmd") ?? "ilspycmd", opts.Flag("--client-only")),
                "layouts" => Layouts.LayoutCommand.Run(opts.Positional(0), opts.Value("--build"), opts.Value("--to") ?? Path.Combine(repo, "out", "layouts")),
                "diff" => IndexDiff.Print(
                    IndexDiff.Compute(Load(outRoot, opts.Positional(0)), Load(outRoot, opts.Positional(1)), opts.Value("--type"), opts.Flag("--generated")),
                    opts.Positional(0), opts.Positional(1), opts.Flag("--list")),
                "show" => Show.Run(Load(outRoot, opts.Positional(0), opts.Flag("--client")), opts.Positional(1), opts.Flag("--il")),
                "xref" => XrefCommand.Run(Load(outRoot, opts.Positional(0), opts.Flag("--client")), opts),
                "ledger" => Ledger.Run(Load(outRoot, opts.Positional(0)),
                    opts.Value("--since") is { } old ? Load(outRoot, old) : null, repo, opts.Flag("--types"), opts.Value("--report"),
                    BuildIndex.LoadClient(Path.Combine(outRoot, opts.Positional(0)))),
                "surface" => Surface.SurfaceCommand.Run(Load(outRoot, opts.Positional(0)), repo, opts.Flag("--check")),
                "packet" => Packet.PacketCommand.Run(Load(outRoot, opts.Positional(0)), Path.Combine(outRoot, opts.Positional(0)), repo, opts),
                "census" => Packet.CensusCommand.Run(Load(outRoot, opts.Positional(0)), Path.Combine(outRoot, opts.Positional(0)), repo, opts),
                "queue" => Packet.QueueCommand.Run(Load(outRoot, opts.Positional(0)), Path.Combine(outRoot, opts.Positional(0)), repo, opts),
                "emit" => Emit.EmitCommand.Run(Load(outRoot, opts.Positional(0)), repo, opts),
                "steptrace" => StepTrace.StepTraceCommand.Run(Load(outRoot, opts.Positional(0)), outRoot, opts),
                _ => Fail(Usage),
            };
        }
        catch (Exception ex) when (ex is IOException or InvalidOperationException or ArgumentException or UnauthorizedAccessException)
        {
            return Fail(ex.Message);
        }
    }

    private static BuildIndex Load(string outRoot, string build, bool withClient = false)
    {
        var dir = Path.Combine(outRoot, build);
        var index = BuildIndex.Load(dir);
        if (!withClient) return index;
        return index.WithClient(BuildIndex.LoadClient(dir)
            ?? throw new InvalidOperationException($"no client-index.json for {build}: rsre snapshot <install> --build {build} --client-only"));
    }

    /// <summary>The repo root, found by walking up from the binary.</summary>
    private static string RepoRoot()
    {
        for (var dir = new DirectoryInfo(AppContext.BaseDirectory); dir != null; dir = dir.Parent)
            if (File.Exists(Path.Combine(dir.FullName, "Cargo.toml")) && Directory.Exists(Path.Combine(dir.FullName, "tools", "rsre")))
                return dir.FullName;
        return Directory.GetCurrentDirectory();
    }

    private static int Fail(string message)
    {
        Console.Error.WriteLine(message);
        return 1;
    }
}

internal sealed class Options
{
    private readonly List<string> _positional = new();
    private readonly Dictionary<string, string?> _named = new();

    public static Options Parse(string[] args)
    {
        var o = new Options();
        for (var i = 0; i < args.Length; i++)
        {
            if (!args[i].StartsWith("--", StringComparison.Ordinal)) { o._positional.Add(args[i]); continue; }
            var takesValue = i + 1 < args.Length && !args[i + 1].StartsWith("--", StringComparison.Ordinal) && IsValued(args[i]);
            o._named[args[i]] = takesValue ? args[++i] : null;
        }
        return o;
    }

    private static bool IsValued(string name) =>
        name is "--build" or "--out" or "--ilspycmd" or "--type" or "--since" or "--repo" or "--systems" or "--census" or "--top" or "--report" or "--crate" or "--to" or "--bind" or "--bind-type" or "--depth";

    public string Positional(int i) => PositionalOrNull(i) ?? throw new ArgumentException("missing argument " + (i + 1));
    public string? PositionalOrNull(int i) => i < _positional.Count ? _positional[i] : null;
    public string? Value(string name) => _named.GetValueOrDefault(name);
    public bool Flag(string name) => _named.ContainsKey(name);
}

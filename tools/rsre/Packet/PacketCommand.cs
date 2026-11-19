namespace Rsre.Packet;

/// <summary><c>rsre packet &lt;build&gt; &lt;system|Type.Method|all&gt; [--systems data/systems.toml]</c>.</summary>
internal static class PacketCommand
{
    public static int Run(BuildIndex index, string buildDir, string repo, Options opts)
    {
        var cfg = SystemsConfig.Load(opts.Value("--systems") ?? Path.Combine(repo, "data", "systems.toml"));
        var what = opts.Positional(1);
        using var build = LoadedBuild.Open(index);
        var builder = new PacketBuilder(index, build, cfg, repo, buildDir);
        var reports = what == "all"
            ? cfg.Systems.Select(builder.ForSystem).ToList()
            : what.Split(',').Select(w => cfg.Systems.FirstOrDefault(s => s.Name == w) is { } sys ? builder.ForSystem(sys) : builder.ForMethod(w)).ToList();
        foreach (var r in reports)
        {
            var (md, _) = PacketWriter.Write(r, repo);
            Console.WriteLine($"{r.System}: {r.Methods.Count} methods ({r.Methods.Count(m => m.Depth == 0)} entries), " +
                              $"{r.Ported} ported, {r.Pinned} pinned, {r.Unported} unported -> {md}");
            foreach (var w in r.Warnings) Console.WriteLine("  warning: " + w);
        }
        return 0;
    }
}

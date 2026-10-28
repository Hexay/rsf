using System.Text.Json;
using System.Text.Json.Serialization;

namespace Rsre.Surface;

/// <summary><c>rsre surface &lt;build&gt; [--check]</c> → <c>data/surface/&lt;build&gt;/surface.json</c>.</summary>
internal static class SurfaceCommand
{
    private static readonly JsonSerializerOptions Json = new()
    {
        WriteIndented = true,
        DefaultIgnoreCondition = JsonIgnoreCondition.WhenWritingNull,
    };

    public static int Run(BuildIndex index, string repo, bool check)
    {
        SurfaceFile surface;
        using (var b = LoadedBuild.Open(index)) surface = Build(b, long.Parse(index.Build));
        var path = Path.Combine(repo, "data", "surface", index.Build, "surface.json");
        Directory.CreateDirectory(Path.GetDirectoryName(path)!);
        File.WriteAllText(path, JsonSerializer.Serialize(surface, Json).ReplaceLineEndings("\n") + "\n");
        var s = surface.Summary;
        Console.WriteLine($"{path}\n  messages {s.Messages}; rpcs {s.Rpcs} ({s.RpcsStatic} fully static = {s.RpcsStaticPct}%, "
            + $"{s.RpcsNoArgs} without args, {s.RpcsProto} proto); console {s.Console} ({s.ConsoleUser} non-admin, {s.ConsoleVars} vars, {s.ConsoleDynamic} dynamic)");
        if (!check) return 0;
        var corpus = Path.Combine(repo, "out", "corpus");
        return SurfaceCheck.Run(surface, Directory.EnumerateDirectories(corpus).Select(d => Path.Combine(d, "tap.jsonl")).Where(File.Exists).Order());
    }

    public static SurfaceFile Build(LoadedBuild b, long build)
    {
        var messages = SurfaceMessages.All(b);
        var rpcs = SurfaceRpcs.All(b);
        var console = SurfaceConsole.All(b);
        var isStatic = rpcs.Count(r => r.Static);
        var summary = new Summary(messages.Count, rpcs.Count, isStatic, Math.Round(100.0 * isStatic / Math.Max(1, rpcs.Count), 1),
            rpcs.Count(r => r.Args.Count == 0), rpcs.Count(r => r.Proto != null),
            console.Count, console.Count(c => !c.Admin), console.Count(c => c.Var), console.Count(c => c.Dynamic == true));
        return new SurfaceFile(build, summary, messages, rpcs, console);
    }
}

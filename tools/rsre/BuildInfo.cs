using System.Text.RegularExpressions;

namespace Rsre;

/// <summary>Locates a build's Managed/ dir and build id from a server install or a C:\rust-builds archive.</summary>
internal static partial class BuildInfo
{
    [GeneratedRegex(@"""buildid""\s+""(\d+)""|^buildid\s+(\d+)", RegexOptions.Multiline)]
    private static partial Regex BuildId();

    public static string ManagedDir(string root)
    {
        foreach (var candidate in new[] { Path.Combine(root, "RustDedicated_Data", "Managed"), Path.Combine(root, "Managed"), root })
            if (File.Exists(Path.Combine(candidate, "Assembly-CSharp.dll"))) return candidate;
        throw new DirectoryNotFoundException("no Assembly-CSharp.dll under " + root);
    }

    /// <summary>
    /// Reads the build id from the appmanifest (or an archive's BUILD.txt), never from steamcmd's exit
    /// status — see rust-seed-reversal's archive notes.
    /// </summary>
    public static string? ReadBuildId(string root)
    {
        var candidates = new[]
        {
            // A steamcmd install (<library>/steamapps/common/<dir>) can carry a stale manifest copy
            // inside itself; the live one is the library's, so it wins.
            Path.Combine(root, "..", "..", "appmanifest_258550.acf"),
            Path.Combine(root, "steamapps", "appmanifest_258550.acf"),
            Path.Combine(root, "appmanifest_258550.acf"),
            Path.Combine(root, "appmanifest_258550.acf.orig"),
            Path.Combine(root, "BUILD.txt"),
        };
        foreach (var file in candidates.Where(File.Exists))
        {
            var m = BuildId().Match(File.ReadAllText(file));
            if (m.Success) return m.Groups[1].Success ? m.Groups[1].Value : m.Groups[2].Value;
        }
        return null;
    }
}

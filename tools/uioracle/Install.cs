using Rsre;

namespace UiOracle;

/// <summary>Finds the install's Managed/ dir; the DLLs are read from there and never copied.</summary>
internal static class Install
{
    const string DefaultBuild = "26139947";

    public static string Dll(Args args, string name)
    {
        var path = Path.Combine(Managed(args), name + ".dll");
        return File.Exists(path) ? path : throw new FileNotFoundException("no " + path);
    }

    public static string Managed(Args args)
    {
        if (args.Value("--managed") is { } dir) return BuildInfo.ManagedDir(dir);
        if (Environment.GetEnvironmentVariable("RUST_SERVER_DIR") is { Length: > 0 } env) return BuildInfo.ManagedDir(env);
        var build = args.Value("--build") ?? DefaultBuild;
        string[] roots = [$"/srv/agents/work/rust-builds/{build}", $"C:/rust-builds/289-{build}", $"C:/rust-builds/{build}"];
        foreach (var root in roots.Where(Directory.Exists)) return BuildInfo.ManagedDir(root);
        throw new DirectoryNotFoundException($"no install of build {build}: pass --managed <dir> or set RUST_SERVER_DIR (tried {string.Join(", ", roots)})");
    }
}

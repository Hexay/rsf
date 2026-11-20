using System.IO.Compression;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using ICSharpCode.Decompiler.CSharp;

namespace StandinGen;

/// On-disk cache of Bodies.Load (`--cache <dir>`): the decompile is a function of the Managed dir's dlls (the
/// decompiler resolves references there), the type list and this generator's and the decompiler's binaries, so
/// the key hashes all of them. Safe to share between worktrees; the newest `Keep` entries stay.
static class BodyCache
{
    const int Keep = 3;

    public sealed record Entry(int Failed, Dictionary<string, string> Inits, Dictionary<string, string> Bodies, Dictionary<string, string> CtorInits);

    public static string PathFor(string dir, string managed, IReadOnlyDictionary<string, List<string>> typesByAsm)
    {
        using var h = IncrementalHash.CreateHash(HashAlgorithmName.SHA256);
        void Add(string s) => h.AppendData(Encoding.UTF8.GetBytes(s + "\n"));
        foreach (var dll in new[] { typeof(BodyCache).Assembly.Location, typeof(CSharpDecompiler).Assembly.Location })
            h.AppendData(File.ReadAllBytes(dll));
        foreach (var dll in Directory.GetFiles(managed, "*.dll").Order(StringComparer.Ordinal))
        {
            Add(Path.GetFileName(dll));
            h.AppendData(File.ReadAllBytes(dll));
        }
        foreach (var (asm, types) in typesByAsm.OrderBy(kv => kv.Key, StringComparer.Ordinal))
        {
            Add("asm " + asm);
            foreach (var t in types) Add(t);
        }
        return Path.Combine(dir, $"bodies-{Convert.ToHexString(h.GetHashAndReset())[..16].ToLowerInvariant()}.json.gz");
    }

    public static Entry? Read(string path)
    {
        if (!File.Exists(path)) return null;
        try
        {
            using var gz = new GZipStream(File.OpenRead(path), CompressionMode.Decompress);
            return JsonSerializer.Deserialize<Entry>(gz);
        }
        catch (Exception e) when (e is IOException or JsonException or InvalidDataException)
        {
            Console.Error.WriteLine($"body cache {path}: {e.Message}; decompiling");
            return null;
        }
    }

    /// Temp file + rename: a concurrent reader sees the old entry or the whole new one.
    public static void Write(string path, Entry e)
    {
        var dir = Path.GetDirectoryName(path)!;
        Directory.CreateDirectory(dir);
        var tmp = $"{path}.{Environment.ProcessId}.tmp";
        using (var gz = new GZipStream(File.Create(tmp), CompressionLevel.Fastest))
            JsonSerializer.Serialize(gz, e);
        File.Move(tmp, path, true);
        foreach (var old in new DirectoryInfo(dir).GetFiles("bodies-*.json.gz").OrderByDescending(f => f.LastWriteTimeUtc).Skip(Keep))
            old.Delete();
    }
}

using System.Buffers.Binary;
using System.Text;

namespace Rsre.Surface;

/// <summary>
/// <c>rsre surface --check</c>: every client message, RPC and console command in tap.jsonl files,
/// matched against the surface (README § surface).
/// </summary>
internal static class SurfaceCheck
{
    /// <summary>Wire type byte, NetworkableId, rpc id (<c>ServerMgr.OnRPCMessage</c>).</summary>
    private const int RpcHeader = 1 + 8 + 4;

    private sealed class Tally
    {
        public readonly Dictionary<string, int> Counts = new();
        public readonly Dictionary<string, string> Examples = new();

        public void Add(string bucket, string key, string example)
        {
            Counts[bucket] = Counts.GetValueOrDefault(bucket) + 1;
            Examples.TryAdd(bucket + " " + key, example);
        }
    }

    public static int Run(SurfaceFile s, IEnumerable<string> taps)
    {
        var rpcs = s.Rpcs.ToLookup(r => r.Id);
        var console = s.Console.ToDictionary(c => c.Name, StringComparer.OrdinalIgnoreCase);
        var globals = s.Console.Where(c => c.Global == true).ToDictionary(c => c.Name[(c.Name.IndexOf('.') + 1)..], StringComparer.OrdinalIgnoreCase);
        var messages = s.Messages.ToDictionary(m => m.Wire);
        var t = new Tally();
        foreach (var path in taps)
        foreach (var line in File.ReadLines(path))
        {
            if (!line.Contains("\"dir\":\"in\"", StringComparison.Ordinal)) continue;
            var raw = Convert.FromHexString(Field(line, "raw"));
            var where = Path.GetFileName(Path.GetDirectoryName(path)) + " len=" + raw.Length;
            if (!messages.TryGetValue(raw[0], out var msg)) { t.Add("message:unhandled", raw[0].ToString(), where); continue; }
            var (fit, _) = Payload.Match(msg.Args, raw.AsSpan(1));
            t.Add("message:" + fit, msg.Type, where);
            if (msg.Type == "RPCMessage" && raw.Length >= RpcHeader) Rpc(t, rpcs, raw, where);
            else if (msg.Type == "ConsoleCommand") Console(t, console, globals, raw, where);
        }
        foreach (var (bucket, n) in t.Counts.OrderBy(kv => kv.Key, StringComparer.Ordinal))
            System.Console.WriteLine($"{bucket,-24} {n}");
        var fine = new[] { ":Exact ", ":ok ", ":exact-static ", "message:Opaque " };
        foreach (var (key, ex) in t.Examples.Where(e => !fine.Any(e.Key.Contains)).OrderBy(e => e.Key, StringComparer.Ordinal))
            System.Console.WriteLine($"  {key}  [{ex}]");
        return 0;
    }

    private static void Rpc(Tally t, ILookup<uint, RpcEntry> rpcs, byte[] raw, string where)
    {
        var id = BinaryPrimitives.ReadUInt32LittleEndian(raw.AsSpan(9));
        var candidates = rpcs[id].ToList();
        if (candidates.Count == 0) { t.Add("rpc:unknown-id", id.ToString(), where); return; }
        var fits = candidates.Select(c => (c, Payload.Match(c.Args, raw.AsSpan(RpcHeader)))).ToList();
        var best = fits.OrderBy(f => f.Item2.Fit).First();
        var shape = string.Join(",", best.c.Args.Select(a => a.Read + (a.Dynamic == true ? "*" : "")));
        var ambiguous = fits.Select(f => f.Item2.Fit).Distinct().Count() > 1 ? " ambiguous" : "";
        t.Add("rpc:" + best.Item2.Fit, best.c.Name, $"{where} used={best.Item2.Used} args={shape}{ambiguous}");
        if (best.Item2.Fit == Fit.Exact && best.c.Static) t.Add("rpc:exact-static", best.c.Name, where);
    }

    private static void Console(Tally t, Dictionary<string, ConsoleEntry> console, Dictionary<string, ConsoleEntry> globals, byte[] raw, string where)
    {
        var len = (int)BinaryPrimitives.ReadUInt32LittleEndian(raw.AsSpan(1));
        var text = Encoding.UTF8.GetString(raw, 5, Math.Min(len, raw.Length - 5)).Trim();
        var space = text.IndexOf(' ');
        var name = space < 0 ? text : text[..space];
        var bare = name.IndexOf('.') <= 0;
        if (bare) name = "global." + name;
        var args = space < 0 ? Array.Empty<string>() : Split(text[(space + 1)..]);
        if (!console.TryGetValue(name, out var c) && !(bare && globals.TryGetValue(name["global.".Length..], out c)))
        {
            t.Add("console:unknown", name, where + " " + text);
            return;
        }
        var bad = c.Args.Select((type, i) => (type, i)).Where(a => a.i < args.Length && !Parses(a.type, args[a.i])).ToList();
        t.Add(bad.Count == 0 ? "console:ok" : "console:bad-arg", name, $"{where} \"{text}\" args={string.Join(",", c.Args)}");
    }

    /// <summary>Whitespace-separated, double quotes group (<c>SplitQuotesStrings</c>).</summary>
    private static string[] Split(string s)
    {
        var parts = new List<string>();
        var cur = new StringBuilder();
        var quoted = false;
        foreach (var ch in s)
        {
            if (ch == '"') { quoted = !quoted; continue; }
            if (char.IsWhiteSpace(ch) && !quoted) { if (cur.Length > 0) parts.Add(cur.ToString()); cur.Clear(); continue; }
            cur.Append(ch);
        }
        if (cur.Length > 0) parts.Add(cur.ToString());
        return parts.ToArray();
    }

    private static bool Parses(string type, string v) => type switch
    {
        "int" => int.TryParse(v, out _),
        "uint" => uint.TryParse(v, out _),
        "long" or "timestamp" or "ticks" => long.TryParse(v, out _),
        "ulong" or "entityid" or "itemid" => ulong.TryParse(v, out _),
        "float" => float.TryParse(v, System.Globalization.NumberStyles.Float, System.Globalization.CultureInfo.InvariantCulture, out _),
        "bool" => bool.TryParse(v, out _) || v is "0" or "1",
        _ => true,
    };

    private static string Field(string line, string key)
    {
        var at = line.IndexOf("\"" + key + "\":\"", StringComparison.Ordinal) + key.Length + 4;
        return line[at..line.IndexOf('"', at)];
    }
}

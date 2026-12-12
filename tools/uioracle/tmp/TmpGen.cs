using System.Text.Json.Nodes;

namespace UiOracle;

/// <summary>Seeded text scenarios. `--level` widens the feature set slice by slice (docs/client/UI-PORT.md § TextMeshPro).</summary>
internal static class TmpGen
{
    public static int Run(Args args)
    {
        ulong seed = ulong.Parse(args.Value("--seed") ?? "1");
        int count = int.Parse(args.Value("--count") ?? "100");
        int level = int.Parse(args.Value("--level") ?? "9");
        string[] fonts = (args.Value("--font") ?? "synth-1").Split(',');
        using var o = args.Value("--out") is { } path ? new StreamWriter(path) { NewLine = "\n" } : new StreamWriter(Console.OpenStandardOutput()) { NewLine = "\n" };
        for (int i = 0; i < count; i++)
        {
            var r = new Rng(seed * 1_000_003UL + (ulong)i);
            o.WriteLine(Scenario(r, $"gen-text:{seed}:{i}", fonts, level).ToJsonString());
        }
        return 0;
    }

    static JsonObject Scenario(Rng r, string src, string[] fonts, int level)
    {
        var f = new JsonObject { ["m_fontSize"] = Floats.Encode(r.Pick(36f, 24f, 14f, 18f, 12f, 48f, 72f, (float)Math.Round(8 + r.Unit() * 60, 1))) };
        var pre = new JsonObject
        {
            ["font"] = r.Pick(fonts),
            ["text"] = TmpText.Plain(r, r.Int(1, 3)),
            ["rect"] = Floats.Pair(r.Pick(200f, 400f, 100f, 640f, (float)r.Int(20, 900)), r.Pick(50f, 100f, 200f, (float)r.Int(10, 400))),
            ["f"] = f,
        };
        return new JsonObject { ["fn"] = "TMP_Text.GenerateTextMesh", ["src"] = src, ["pre"] = pre };
    }
}

/// <summary>Text strings: words from the characters the synthetic and real tables both hold.</summary>
internal static class TmpText
{
    const string Letters = "etaoinshrdlucmfwypvbgkqjxzETAOINSHRDLUCMFWYPVBGKQJXZ";

    public static string Word(Rng r, int max = 9)
    {
        var w = new char[r.Int(1, max)];
        for (int i = 0; i < w.Length; i++) w[i] = Letters[Math.Min(r.Int(0, Letters.Length - 1), r.Int(0, Letters.Length - 1))];
        return new string(w);
    }

    public static string Plain(Rng r, int words) => string.Join(" ", Enumerable.Range(0, words).Select(_ => Word(r)));
}

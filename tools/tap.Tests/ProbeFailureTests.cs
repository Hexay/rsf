using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Text.Json;
using System.Threading;
using HarmonyLib;
using Rsf.Tap;
using Xunit;

/// Past long.MaxValue: `ProbeValue.Append`'s Convert.ToInt64 throws on it.
public enum Unwritable : ulong { Value = ulong.MaxValue }

public class ProbeFixture
{
    public int Ran;

    public int Plain(int x) => x + 1;

    public int BadArg(Unwritable u) { Ran += Plain(0); return 7; }

    public int BadSnapshot(int x) { Ran += Plain(0); return 8; }

    public Unwritable BadRet(int x) { Ran += Plain(0); return Unwritable.Value; }

    public int Outer(Func<ProbeFixture, int> inner) => Plain(0) + inner(this) + Plain(1);
}

/// A record the tap can't write must cost only that record: the game's method runs, returns its value, the calls around
/// it keep their depth (`replay vectors` pairs callees by it), and a `failed` skip line stands where it was.
public class ProbeFailureTests : IDisposable
{
    private const BindingFlags Any = BindingFlags.Static | BindingFlags.NonPublic | BindingFlags.Public;
    private static FieldInfo F(string name) => typeof(ProbeTap).GetField(name, Any);
    private readonly string _dir = Directory.CreateTempSubdirectory("tap-tests").FullName;
    private readonly Harmony _harmony = new Harmony("tap.tests");
    private readonly List<string> _warnings = new List<string>();

    public ProbeFailureTests()
    {
        F("_mainThread").SetValue(null, Thread.CurrentThread.ManagedThreadId);
        F("_harmony").SetValue(null, _harmony);
        F("_dir").SetValue(null, _dir);
        ((System.Collections.IDictionary)F("Bounds").GetValue(null)).Clear();
        ((HashSet<string>)F("FailedFns").GetValue(null)).Clear();
        F("Warn").SetValue(null, (Action<string>)_warnings.Add);
        typeof(ProbeTap).GetMethod("Open", Any).Invoke(null, new object[] { FileMode.Create });
        // a clock makes BadSnapshot a vector probe: Time.time has no engine behind it here
        var specs = ProbeConfig.Parse(@"
            [[probe]]
            fn = ""ProbeFixture.Outer""
            [[probe]]
            fn = ""ProbeFixture.Plain""
            ret = true
            [[probe]]
            fn = ""ProbeFixture.BadArg""
            [[probe]]
            fn = ""ProbeFixture.BadSnapshot""
            clock = true
            [[probe]]
            fn = ""ProbeFixture.BadRet""
            ret = true");
        Assert.Equal(5, typeof(ProbeTap).GetMethod("PatchAll", Any).Invoke(null, new object[] { specs }));
    }

    public void Dispose()
    {
        _harmony.UnpatchAll("tap.tests");
        ((System.Collections.IList)F("Patched").GetValue(null)).Clear();
        ProbeTap.Close();
        Directory.Delete(_dir, true);
    }

    public static IEnumerable<object[]> Failing() => new[]
    {
        new object[] { "BadArg", "entry", (Func<ProbeFixture, int>)(f => f.BadArg(Unwritable.Value)), 7 },
        new object[] { "BadSnapshot", "entry", (Func<ProbeFixture, int>)(f => f.BadSnapshot(3)), 8 },
        new object[] { "BadRet", "exit", (Func<ProbeFixture, int>)(f => f.BadRet(3) == Unwritable.Value ? 9 : -1), 9 },
    };

    [Theory]
    [MemberData(nameof(Failing))]
    public void FailedRecordCostsOnlyItself(string fn, string side, Func<ProbeFixture, int> call, int value)
    {
        var f = new ProbeFixture();
        Assert.Equal(1 + value + 2, f.Outer(call));
        Assert.Equal(1 + value + 2, f.Outer(call));
        Assert.Equal(2, f.Ran);
        Assert.Equal(0, F("_depth").GetValue(null));
        Assert.Equal(0, F("_open").GetValue(null));

        ProbeTap.Close();
        var records = File.ReadAllLines(Path.Combine(_dir, "probe.jsonl"))
            .Select(l => JsonDocument.Parse(l).RootElement)
            .Select(r => (r.GetProperty("fn").GetString().Split('.').Last(), r.GetProperty("depth").GetInt32(),
                r.TryGetProperty("skip", out _) && r.TryGetProperty("failed", out _)));
        // the failed call's own callee stays under it, not under Outer
        var one = new[] { ("Plain", 1, false), ("Plain", 2, false), (fn, 1, true), ("Plain", 1, false), ("Outer", 0, false) };
        Assert.Equal(one.Concat(one), records);
        Assert.StartsWith($"[rsf-tap] probe record failed at {side}: ProbeFixture.{fn}: ", Assert.Single(_warnings));
    }
}

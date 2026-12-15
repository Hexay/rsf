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

// the tap's state is static
[assembly: CollectionBehavior(DisableTestParallelization = true)]

/// The probe tap armed on this thread without a server, writing to its own directory.
public abstract class ArmedTap : IDisposable
{
    private const BindingFlags Any = BindingFlags.Static | BindingFlags.NonPublic | BindingFlags.Public;
    protected static FieldInfo F(string name) => typeof(ProbeTap).GetField(name, Any);
    private readonly string _dir = Directory.CreateTempSubdirectory("tap-tests").FullName;
    private readonly Harmony _harmony = new Harmony("tap.tests");
    protected readonly List<string> Warnings = new List<string>();

    protected void Arm(int probes, string toml)
    {
        F("_mainThread").SetValue(null, Thread.CurrentThread.ManagedThreadId);
        F("_maxed").SetValue(null, 0L);
        F("_harmony").SetValue(null, _harmony);
        F("_dir").SetValue(null, _dir);
        ((System.Collections.IDictionary)F("Bounds").GetValue(null)).Clear();
        ((HashSet<string>)F("FailedFns").GetValue(null)).Clear();
        F("Warn").SetValue(null, (Action<string>)Warnings.Add);
        typeof(ProbeTap).GetMethod("Open", Any).Invoke(null, new object[] { FileMode.Create });
        Assert.Equal(probes, typeof(ProbeTap).GetMethod("PatchAll", Any).Invoke(null, new object[] { ProbeConfig.Parse(toml) }));
    }

    protected JsonElement[] Records()
    {
        ProbeTap.Close();
        return File.ReadAllLines(Path.Combine(_dir, "probe.jsonl")).Select(l => JsonDocument.Parse(l).RootElement).ToArray();
    }

    public void Dispose()
    {
        _harmony.UnpatchAll("tap.tests");
        ((System.Collections.IList)F("Patched").GetValue(null)).Clear();
        ProbeTap.Close();
        Directory.Delete(_dir, true);
    }
}

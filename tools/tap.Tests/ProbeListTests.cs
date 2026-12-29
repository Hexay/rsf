using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Reflection;
using HarmonyLib;
using Rsf.Tap;
using Xunit;

/// tools/probe-check.sh: the list named by PROBE_LIST through the tap's own parser and binder, without a server.
public class ProbeListTests
{
    private const BindingFlags Any = BindingFlags.Static | BindingFlags.NonPublic | BindingFlags.Public;

    private static object Call(Type type, string name, params object[] args)
    {
        try { return type.GetMethod(name, Any).Invoke(null, args); }
        catch (TargetInvocationException ex) { throw ex.InnerException; }
    }

    /// Writes to PROBE_LIST_OUT: `ok` with the number of methods the list arms (the figure the server's log must repeat), or `bad` with why not.
    [Fact]
    public void Every_probe_of_the_list_resolves()
    {
        var path = Environment.GetEnvironmentVariable("PROBE_LIST");
        if (string.IsNullOrEmpty(path)) return;
        var bad = new List<string>();
        var armed = 0;
        try { armed = Check(ProbeConfig.Load(path), bad); }
        catch (FormatException ex) { bad.Add(ex.Message); }
        var to = Environment.GetEnvironmentVariable("PROBE_LIST_OUT");
        File.WriteAllText(Path.Combine(to, bad.Count == 0 ? "ok" : "bad"), bad.Count == 0 ? armed + "\n" : string.Join("\n", bad) + "\n");
        Assert.Empty(bad);
    }

    private static int Check(List<ProbeSpec> specs, List<string> bad)
    {
        var armed = new HashSet<MethodInfo>();
        foreach (var spec in specs)
        {
            try
            {
                var methods = Targets(spec);
                if (methods.Count == 0) bad.Add($"{spec.Fn}: no such method");
                var names = methods.SelectMany(m => m.GetParameters()).Select(p => p.Name).Append("this").ToHashSet();
                bad.AddRange((spec.Args ?? Array.Empty<string>()).Where(a => !names.Contains(a)).Select(a => $"{spec.Fn}: no parameter {a}"));
                var vector = VectorSpec.Bind(spec);
                foreach (var m in methods.Where(armed.Add))
                    Call(typeof(ProbeTap), "Bind", spec, spec.Fn, m, null, vector);
            }
            catch (Exception ex) { bad.Add($"{spec.Fn}: {ex.Message}"); }
        }
        bad.AddRange(specs.Where(s => s.Within != null && specs.All(o => o.Fn != s.Within)).Select(s => $"{s.Fn}: within {s.Within} is not probed"));
        return armed.Count;
    }

    /// As ProbeTap.PatchAll picks them.
    private static List<MethodInfo> Targets(ProbeSpec spec)
    {
        var dot = spec.Fn.LastIndexOf('.');
        var type = (Type)Call(typeof(ProbeTap), "TypeOf", spec.Fn.Substring(0, dot));
        if (type == null) return new List<MethodInfo>();
        var declared = AccessTools.GetDeclaredMethods(type).Where(m => m.Name == spec.Fn.Substring(dot + 1) && !m.IsGenericMethodDefinition).ToList();
        var targets = declared.Where(m => !m.IsAbstract).ToList();
        if (spec.Overrides) targets.AddRange(ProbeTargets.Overrides(type, declared).Select(t => t.Item2));
        return targets;
    }
}

using System.Reflection;
using System.Text.Json;
using System.Text.Json.Nodes;
using UiNative;

namespace UiOracle;

/// <summary>A scenario kind: builds the scene, drives the install's code, returns `post` (one entry per pass).</summary>
internal interface IKind
{
    JsonArray Run(JsonElement scenario);
}

/// <summary>Runs each scenario of a file through its kind (chosen by `fn`), with a watchdog for originals that never return.</summary>
internal static class Runner
{
    public static int Run(Args args)
    {
        var kinds = new Dictionary<string, IKind>();
        int from = int.Parse(args.Value("--from") ?? "0");
        using var o = args.Value("--out") is { } path ? new StreamWriter(path, append: from > 0) { NewLine = "\n" } : new StreamWriter(Console.OpenStandardOutput()) { NewLine = "\n" };
        int scenarios = 0, nodes = 0, threw = 0, index = -1;
        foreach (var line in File.ReadLines(args.Positional(0)).Where(l => l.Length > 0))
        {
            if (++index < from) continue;
            var scenario = JsonNode.Parse(line)!.AsObject();
            scenario.Remove("post");
            string fn = scenario["fn"]!.GetValue<string>();
            if (!kinds.TryGetValue(fn, out var kind)) kinds[fn] = kind = Kind(fn);
            var work = Task.Run(() =>
            {
                var post = kind.Run(JsonDocument.Parse(line).RootElement);
                return (Post: post, Log: World.Log.ToArray());
            });
            try
            {
                // A prefab of the install runs to thousands of nodes: the allowance grows with the scene.
                double allowed = 5 + (scenario["pre"]?["nodes"] is JsonArray sized ? sized.Count / 25.0 : 0);
                if (!work.Wait(TimeSpan.FromSeconds(allowed)))
                {
                    // A spinning worker shares the DLL's statics with every later scenario: the rest runs in a fresh process.
                    Console.Error.WriteLine($"{scenario["src"]}: HUNG, no result in {allowed:0} s (dropped); {scenarios} scenarios, {nodes} node rects, {threw} threw before it");
                    o.Dispose();
                    string[] again = [.. Environment.GetCommandLineArgs().TakeWhile(a => a != "--from"), "--from", (index + 1).ToString()];
                    using var rest = System.Diagnostics.Process.Start(Environment.ProcessPath!, again);
                    rest.WaitForExit();
                    Environment.Exit(rest.ExitCode);
                }
            }
            catch (AggregateException e)
            {
                var inner = e.InnerException is TargetInvocationException t ? t.InnerException : e.InnerException;
                if (inner is NotSupportedException or MissingMethodException or TypeLoadException or FileNotFoundException) throw inner;
                threw++;
                Console.Error.WriteLine($"{scenario["src"]}: {inner?.GetType().Name}: {inner?.Message} (dropped)");
                if (args.Flag("--trace")) Console.Error.WriteLine(inner);
                continue;
            }
            if (work.Result.Log.Length > 0)
            {
                threw++;
                Console.Error.WriteLine($"{scenario["src"]}: logged {string.Join("; ", work.Result.Log.Take(3))} (dropped)");
                continue;
            }
            scenario["post"] = work.Result.Post;
            scenarios++;
            nodes += work.Result.Post.Sum(pass => pass is JsonArray a ? a.Count : 1);
            o.WriteLine(scenario.ToJsonString());
        }
        Console.Error.WriteLine($"uioracle: {scenarios} scenarios, {nodes} node rects, {threw} threw{(from > 0 ? $" (from scenario {from})" : "")}");
        return 0;
    }

    static IKind Kind(string fn) => fn switch
    {
        "FlexElementBase.PerformLayout" => new FlexKind(),
        "LayoutRebuilder.Rebuild" or "RustLayout.DoLayout" or "RustLayoutOrder.ApplyOrder" => new UguiKind(),
        "CanvasScaler.Handle" => new ScalerKind(),
        "Slider.Set" => new ControlKind(),
        "ScrollRect.InternalCalculateOffset" => new CallKind(),
        "ScrollRect.LateUpdate" => new ScrollKind(),
        "Selectable.DoStateTransition" => new SelectKind(),
        "RustControl.ApplyStyles" or "RustButton.ApplyStyle" => new WritesKind(),
        "Graphic.DoMeshGeneration" => new MeshKind(),
        "RectMask2D.PerformClipping" => new ClipKind(),
        "Graphic.Rebuild" => new GraphicKind(),
        "Mask.GetModifiedMaterial" => new MaskKind(),
        "Prefab.Layout" or "Prefab.Graphics" => new PrefabKind(),
        "LeanTween.linear" => new EaseKind(),
        "LeanTween.update" => new TweenKind(),
        "FlexTransition.SwitchState" => new TransitionKind(),
        EventsGen.Fn or EventsGen.DragFn => new EventsKind(),
        _ => throw new ArgumentException("no scenario kind for fn " + fn),
    };
}

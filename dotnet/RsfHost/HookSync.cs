using System.Collections;
using System.Reflection;
using Oxide.Core;

namespace RsfHost;

/// Feeds the Rust-side subscription bitset: after each call, compares which of the hooks the
/// server has sites for have ≥1 subscriber (PluginManager.hookSubscriptions) with what Rust last
/// heard. Only those few names are looked up, so this costs a handful of dictionary probes.
static class HookSync
{
    static string[] names = Array.Empty<string>();
    static bool[] last = Array.Empty<bool>();
    static FieldInfo? subsField;
    static PropertyInfo? pluginsProp;

    public static void Init(string[] hooks)
    {
        names = hooks;
        last = new bool[hooks.Length];
    }

    /// The hook at a Rust `Hook` index (boot passes them in bit order).
    public static string? Name(uint index) => index < names.Length ? names[index] : null;

    public static void Refresh()
    {
        var manager = Interface.Oxide?.RootPluginManager;
        if (manager == null || names.Length == 0) return;
        subsField ??= manager.GetType().GetField("hookSubscriptions", BindingFlags.NonPublic | BindingFlags.Instance);
        if (subsField?.GetValue(manager) is not IDictionary subs) return;
        lock (subs)
        {
            for (var i = 0; i < names.Length; i++)
            {
                var any = false;
                if (subs.Contains(names[i]) && subs[names[i]] is { } entry)
                {
                    pluginsProp ??= entry.GetType().GetProperty("Plugins");
                    any = pluginsProp?.GetValue(entry) is ICollection { Count: > 0 };
                }
                if (any == last[i]) continue;
                last[i] = any;
                Host.HookSubscribed(names[i], any);
            }
        }
    }
}

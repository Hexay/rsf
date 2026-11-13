using System;
using System.IO;
using System.Reflection;

/// Vanilla's HarmonyMods loader, decompiled except for these: the stand-in has no Mono.Cecil (vanilla
/// renames each mod assembly with it so a reload can coexist; `Assembly.Load(byte[])` gets its own
/// load context here, which does the same).
public static partial class HarmonyLoader
{
    // The host's Harmony, not a byte copy of the install's: that one fails every patch on .NET 9, and
    // routing reads patches from this instance (docs/server/PLUGINS.md § Harmony routing).
    public static void EnsureHarmonyIsLoaded()
    {
        if (harmonyAssembly != null) return;
        harmonyAssembly = Assembly.Load("0Harmony");
        ReflectionFields.Instance = new ReflectionFields();
    }

    public static void LoadHarmonyMods()
    {
        try
        {
            EnsureHarmonyIsLoaded();
            Harmony.DEBUG = true;
            var root = Path.Combine(UnityEngine.Application.dataPath, "..");
            if (string.IsNullOrEmpty(Environment.GetEnvironmentVariable("HARMONY_LOG_FILE")))
                Environment.SetEnvironmentVariable("HARMONY_LOG_FILE", Path.Combine(root, "harmony_log.txt"));
            try { FileLog.Reset(); } catch { }
            modPath = Path.Combine(root, "HarmonyMods");
            if (!Directory.Exists(modPath))
            {
                try { Directory.CreateDirectory(modPath); } catch { }
                return;
            }
            UnityEngine.Debug.Log("Set harmony directory to '" + modPath + "'");
            AppDomain.CurrentDomain.AssemblyResolve += (_, args) =>
            {
                var name = args.Name.Split(',')[0];
                if (name.StartsWith("MonoMod.")) return harmonyAssembly;
                if (assemblyNames.TryGetValue(name, out var loaded)) return loaded;
                var path = Path.Combine(modPath, name + ".dll");
                return File.Exists(path) ? LoadAssembly(path) : null;
            };
            foreach (var dll in Directory.EnumerateFiles(modPath, "*.dll"))
                if (!string.IsNullOrEmpty(dll) && !IsKnownDependency(Path.GetFileNameWithoutExtension(dll)))
                    TryLoadMod(dll);
        }
        catch (Exception e)
        {
            UnityEngine.Debug.LogException(e);
        }
        finally
        {
            FileLog.FlushBuffer();
        }
    }

    public static Assembly LoadAssembly(string assemblyPath)
    {
        if (!File.Exists(assemblyPath)) return null;
        var assembly = Assembly.Load(File.ReadAllBytes(assemblyPath));
        assemblyNames[assembly.GetName().Name] = assembly;
        return assembly;
    }
}

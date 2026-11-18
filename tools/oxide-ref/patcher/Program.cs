using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text.RegularExpressions;
using System.Threading;
using Mono.Cecil;
using Oxide.Patcher.Common;
using Oxide.Patcher.Hooks;
using Oxide.Patcher.Patching;

namespace Oxide.Patcher
{
    // Headless driver for the upstream Oxide.Patcher core (same flow as `OxidePatcher.exe -c -p <managed> <opj>`).
    // Usage: OxidePatcher <project.opj> <managedDir> <Oxide.Core.dll> <logFile> [--check-only]
    internal static class Program
    {
        public static Project PatchProject;

        public static AssemblyDefinition OxideAssembly { get; private set; }

        private static int Main(string[] args)
        {
            Thread.CurrentThread.CurrentCulture = CultureInfo.InvariantCulture;
            if (args.Length == 2 && args[0] == "--verify")
            {
                return Verify(Path.GetFullPath(args[1]));
            }

            if (args.Length < 4)
            {
                Console.Error.WriteLine("usage: OxidePatcher <project.opj> <managedDir> <Oxide.Core.dll> <logFile> [--check-only]");
                return 2;
            }

            string opj = args[0], managed = Path.GetFullPath(args[1]), logFile = args[3];
            bool checkOnly = args.Contains("--check-only");
            OxideAssembly = AssemblyDefinition.ReadAssembly(args[2]);
            PatchProject = Project.Load(opj, managed);
            if (PatchProject == null)
            {
                return 2;
            }

            List<Hook> hooks = PatchProject.Manifests.SelectMany(m => m.Hooks).ToList();
            HashSet<string> preFlagged = new HashSet<string>(hooks.Where(h => h.Flagged).Select(h => h.Name));

            foreach (var manifest in PatchProject.Manifests)
            {
                string original = OriginalPath(managed, manifest.AssemblyName);
                if (!File.Exists(original))
                {
                    File.Copy(Path.Combine(managed, manifest.AssemblyName), original);
                }
            }

            List<string> missing = FindMissingTargets(managed);
            using StreamWriter log = new StreamWriter(logFile, false);
            foreach (string m in missing)
            {
                log.WriteLine($"MISSING TARGET {m}");
            }

            HashSet<string> applied = new HashSet<string>(), failed = new HashSet<string>(), ignored = new HashSet<string>();
            int modsApplied = 0, fieldsApplied = 0, otherFailures = 0;
            Regex appliedRx = new Regex(@"^Applied hooks? (.+) to \S+::\S+$");
            Regex failedRx = new Regex(@"^Failed to apply hook (.+?)(, invalid injection index specified!)?$");
            Regex ignoredRx = new Regex(@"^Ignored hook (\S+) as");
            string fatal = null;

            if (!checkOnly)
            {
                Patching.Patcher patcher = new Patching.Patcher(PatchProject, false);
                patcher.OnLogMessage += line =>
                {
                    log.WriteLine(line);
                    Match m;
                    if ((m = appliedRx.Match(line)).Success)
                    {
                        // Names like "CanUseLockedEntity [CodeLock, open]" contain the list separator.
                        string list = ", " + m.Groups[1].Value + ", ";
                        foreach (Hook h in hooks.Where(h => list.Contains(", " + h.Name + ", ")))
                        {
                            applied.Add(h.Name);
                        }
                    }
                    else if ((m = failedRx.Match(line)).Success)
                    {
                        failed.Add(m.Groups[1].Value);
                    }
                    else if ((m = ignoredRx.Match(line)).Success)
                    {
                        ignored.Add(m.Groups[1].Value);
                    }
                    else if (line.StartsWith("Applied modifier changes"))
                    {
                        modsApplied++;
                    }
                    else if (line.StartsWith("Applied new field"))
                    {
                        fieldsApplied++;
                    }
                    else if (line.StartsWith("Failed") || line.StartsWith("Ignored"))
                    {
                        otherFailures++;
                    }
                };

                try
                {
                    patcher.Patch();
                }
                catch (Exception e)
                {
                    fatal = e.Message;
                    log.WriteLine($"FATAL {e}");
                }
            }

            int modifiers = PatchProject.Manifests.Sum(m => m.Modifiers.Count);
            int fields = PatchProject.Manifests.Sum(m => m.Fields.Count);
            Console.WriteLine($"opj {Path.GetFileName(opj)}: {PatchProject.Manifests.Count} manifests ({string.Join(", ", PatchProject.Manifests.Select(m => m.AssemblyName))})");
            Console.WriteLine($"hooks {hooks.Count}: applied {hooks.Count(h => applied.Contains(h.Name))}, failed {hooks.Count(h => failed.Contains(h.Name))}, ignored(flagged) {ignored.Count} (pre-flagged in opj {preFlagged.Count}), missing targets {missing.Count}");
            Console.WriteLine($"modifiers {modsApplied}/{modifiers} applied, fields {fieldsApplied}/{fields} applied, other failed/ignored lines {otherFailures}");
            foreach (string name in failed.Take(30))
            {
                Console.WriteLine($"  failed: {name}");
            }

            foreach (Hook h in hooks.Where(h => !applied.Contains(h.Name) && !failed.Contains(h.Name) && !ignored.Contains(h.Name)).Take(30))
            {
                Console.WriteLine($"  no log line: {h.Name} ({h.TypeName}::{h.Signature.Name}, base {h.BaseHook?.Name ?? "-"}, child {h.ChildHook?.Name ?? "-"})");
            }

            foreach (string m in missing.Take(30))
            {
                Console.WriteLine($"  missing target: {m}");
            }

            if (fatal != null)
            {
                Console.WriteLine($"FATAL: {fatal}");
                return 1;
            }

            return failed.Count == 0 && missing.Count == 0 ? 0 : 3;
        }

        // Static check of an installed Managed dir: InitOxide site, Oxide.Core call sites per assembly, injected IPlayer field.
        private static int Verify(string managed)
        {
            ReaderParameters rp = new ReaderParameters { AssemblyResolver = new PatcherAssemblyResolver(managed) };
            List<string> initSites = new List<string>();
            foreach (string name in new[] { "Assembly-CSharp", "Facepunch.Console", "Facepunch.Network", "Facepunch.Rcon", "Facepunch.Sqlite", "Facepunch.UnityEngine", "Rust.Clans.Local" })
            {
                AssemblyDefinition asm = AssemblyDefinition.ReadAssembly(Path.Combine(managed, name + ".dll"), rp);
                int calls = 0, methods = 0;
                foreach (MethodDefinition m in asm.Modules.SelectMany(x => x.GetTypes()).SelectMany(t => t.Methods).Where(m => m.HasBody))
                {
                    int here = 0;
                    foreach (var ins in m.Body.Instructions)
                    {
                        if (ins.Operand is MethodReference mr && mr.DeclaringType.FullName == "Oxide.Core.Interface")
                        {
                            here++;
                            if (mr.Name == "Initialize")
                            {
                                initSites.Add($"{m.DeclaringType.FullName}::{m.Name} -> {mr.DeclaringType.Scope.Name}!{mr.FullName}");
                            }
                        }
                    }

                    calls += here;
                    methods += here > 0 ? 1 : 0;
                }

                bool refsCore = asm.MainModule.AssemblyReferences.Any(a => a.Name == "Oxide.Core");
                Console.WriteLine($"{name}: refs Oxide.Core={refsCore}, {calls} Oxide.Core.Interface calls in {methods} methods");
            }

            AssemblyDefinition game = AssemblyDefinition.ReadAssembly(Path.Combine(managed, "Assembly-CSharp.dll"), rp);
            FieldDefinition iplayer = game.MainModule.GetType("BasePlayer")?.Fields.FirstOrDefault(f => f.Name == "IPlayer");
            Console.WriteLine($"BasePlayer.IPlayer field: {(iplayer == null ? "MISSING" : iplayer.FieldType.FullName)}");
            Console.WriteLine(initSites.Count == 1 ? $"InitOxide: {initSites[0]}" : $"InitOxide: {initSites.Count} sites (expected 1)");
            return initSites.Count == 1 && iplayer != null ? 0 : 1;
        }

        private static string OriginalPath(string dir, string assemblyName) =>
            Path.Combine(dir, Path.GetFileNameWithoutExtension(assemblyName) + "_Original" + Path.GetExtension(assemblyName));

        // Upstream aborts the whole run on the first hook whose method is gone; list them all up front instead.
        private static List<string> FindMissingTargets(string managed)
        {
            List<string> missing = new List<string>();
            ReaderParameters rp = new ReaderParameters { AssemblyResolver = new PatcherAssemblyResolver(managed) };
            foreach (var manifest in PatchProject.Manifests)
            {
                AssemblyDefinition asm = AssemblyDefinition.ReadAssembly(OriginalPath(managed, manifest.AssemblyName), rp);
                Dictionary<string, TypeDefinition> types = asm.Modules.SelectMany(m => m.GetTypes()).GroupBy(t => t.FullName).ToDictionary(g => g.Key, g => g.First());
                foreach (Hook hook in manifest.Hooks.Where(h => !h.Flagged))
                {
                    if (!types.TryGetValue(hook.TypeName, out TypeDefinition type))
                    {
                        missing.Add($"{hook.Name} (type {hook.TypeName})");
                    }
                    else if (type.Methods.Count(m => Utility.GetMethodSignature(m).Equals(hook.Signature)) != 1)
                    {
                        missing.Add($"{hook.Name} ({hook.TypeName}::{hook.Signature.Name})");
                    }
                }
            }

            return missing;
        }
    }
}

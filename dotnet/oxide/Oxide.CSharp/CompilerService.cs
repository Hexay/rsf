using ObjectStream.Data;
using Oxide.Core;
using Oxide.Core.Extensions;
using Oxide.Core.Logging;
using Oxide.Logging;
using Oxide.Plugins;
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.RegularExpressions;

namespace Oxide.CSharp
{
    /// Replaces Oxide's out-of-process Oxide.Compiler with in-process Roslyn (RoslynCompiler); same
    /// surface as the upstream class so CSharpPluginLoader is unchanged.
    internal class CompilerService
    {
        private static readonly Regex SymbolEscape = new Regex(@"[^\w\d]", RegexOptions.Compiled);
        private int lastId;
        private string[] preprocessor = Array.Empty<string>();

        public CompilerService(Extension extension) { }

        public bool Installed => true;

        internal bool Precheck()
        {
            var symbols = new List<string> { "OXIDE", "OXIDEMOD" };
            Extension game = Interface.Oxide.GetAllExtensions().SingleOrDefault(e => e.IsGameExtension);
            if (game != null)
            {
                string name = game.Name.ToUpperInvariant();
                string branch = game.Branch?.ToUpperInvariant() ?? "PUBLIC";
                symbols.Add(Escape(name));
                symbols.Add(Escape(name + "_" + branch));
                if (game.Version != default)
                {
                    symbols.Add(Escape(name + "_" + game.Version));
                    symbols.Add(Escape(name + "_" + game.Version + "_" + branch));
                }
            }
            foreach (Extension ext in Interface.Oxide.GetAllExtensions())
            {
                try { symbols.AddRange(ext.GetPreprocessorDirectives().Select(Escape)); }
                catch (Exception ex) { Interface.Oxide.LogException($"Preprocessor directives of {ext.Name}", ex); }
            }
            symbols.AddRange(Interface.Oxide.Config.Compiler.PreprocessorDirectives);
            // The stand-in is generated publicized, so the symbol holds whatever the config says.
            symbols.Add("OXIDE_PUBLICIZED");
            preprocessor = symbols.Distinct().ToArray();
            return true;
        }

        internal void Compile(CompilablePlugin[] plugins, Action<Compilation> callback)
        {
            var compilation = new Compilation(lastId++, callback, plugins);
            compilation.Prepare(() => Run(compilation));
        }

        internal void OnCompileTimeout() { }

        internal void Stop(bool synchronous, string reason) { }

        // On the ThreadPool (Compilation.Prepare); Completed() hands the result back via NextTick.
        private void Run(Compilation compilation)
        {
            if (compilation.plugins.Count < 1) return;
            compilation.Started();
            compilation.startedAt = Interface.Oxide.Now;
            var sources = new List<(string path, byte[] data, CompilablePlugin owner)>();
            var included = new HashSet<string>();
            foreach (CompilablePlugin plugin in compilation.plugins)
            {
                if (plugin.ScriptSource == null || plugin.ScriptSource.Length == 0)
                {
                    plugin.CompilerErrors = "No data contained in .cs file";
                    continue;
                }
                foreach (string include in plugin.IncludePaths.Distinct().Where(included.Add))
                {
                    if (File.Exists(include)) sources.Add((include, File.ReadAllBytes(include), null));
                }
                sources.Add((plugin.ScriptPath ?? plugin.ScriptName, plugin.ScriptSource, plugin));
            }
            if (sources.Count == 0)
            {
                compilation.Completed();
                return;
            }
            try
            {
                byte[] image = RoslynCompiler.Compile(compilation.name, sources, compilation.references.Values.ToArray(), preprocessor);
                compilation.endedAt = Interface.Oxide.Now;
                BlameMissingDependencies(compilation);
                if (image == null) compilation.Completed();
                else compilation.Completed(image);
            }
            catch (Exception ex)
            {
                foreach (CompilablePlugin p in compilation.plugins) p.CompilerErrors = ex.Message;
                Log(LogType.Error, "Compiler failed", ex);
                compilation.Completed();
            }
        }

        /// Upstream's OnMessage: a plugin whose errors come with a required plugin not in the build
        /// reports "Missing dependencies", and stays compilable once that dependency is fixed.
        private static void BlameMissingDependencies(Compilation compilation)
        {
            foreach (CompilablePlugin plugin in compilation.plugins.Where(p => p.CompilerErrors != null))
            {
                string[] missing = plugin.Requires.Where(n => !compilation.IncludesRequiredPlugin(n)).ToArray();
                if (missing.Length == 0) continue;
                // Its own errors after the line: a cycle's other side may be the one at fault.
                plugin.CompilerErrors = $"Missing dependencies: {string.Join(",", missing)}\n{plugin.CompilerErrors}";
                plugin.FailedSourceAt = default;
                Log(LogType.Error, $"[Error][{plugin.ScriptName}] Missing dependencies: {string.Join(",", missing)}");
            }
        }

        private static string Escape(string s) => SymbolEscape.Replace(s, "_");

        internal static void Log(LogType type, string message, Exception exception = null) =>
            Interface.Oxide.RootLogger.WriteDebug(type, LogEvent.Compile, "CSharp", message, exception);
    }
}

using System;
using System.Collections.Generic;
using System.Linq;
using System.Reflection;

namespace Rsf.Truth
{
    /// <summary>
    /// convars.json from ConsoleSystem.Index.All (ConsoleGen.All, registered in Bootstrap.Init_Tier0).
    /// Commands carry no type, so each is joined to its [ServerVar]/[ClientVar] member on a
    /// [ConsoleSystem.Factory] class by "factory.member" name.
    /// </summary>
    internal static class ConvarDump
    {
        private const BindingFlags Members = BindingFlags.Static | BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.DeclaredOnly;

        public static void Convars(Out o)
        {
            var sources = Sources();
            var list = new List<object>();
            foreach (var c in ConsoleSystem.Index.All.OrderBy(c => c.FullName, StringComparer.Ordinal))
            {
                var d = Out.Obj();
                d["fullName"] = c.FullName;
                d["parent"] = c.Parent;
                d["name"] = c.Name;
                d["variable"] = c.Variable;
                d["help"] = string.IsNullOrEmpty(c.Description) ? null : c.Description;
                d["arguments"] = string.IsNullOrEmpty(c.Arguments) ? null : c.Arguments;
                // DefaultValue is the static initializer read at Index.Initialize; Default (attribute) is applied over it by Index.Reset.
                d["defaultValue"] = c.Variable ? c.DefaultValue : null;
                d["defaultOverride"] = c.Default;
                d["current"] = c.Variable ? Game.Try(() => c.String) : null;
                d["flags"] = Flags(c);
                if (sources.TryGetValue(c.FullName, out var src))
                {
                    d["type"] = src.Key;
                    d["source"] = src.Value;
                }
                list.Add(d);
            }
            o.Write("convars.json", list, list.Count);
        }

        private static List<object> Flags(ConsoleSystem.Command c)
        {
            var flags = new List<object>();
            void Add(bool on, string name) { if (on) flags.Add(name); }
            Add(c.ServerAdmin, "ServerAdmin");
            Add(c.ServerUser, "ServerUser");
            Add(c.RconOnly, "RconOnly");
            Add(c.ClientAdmin, "ClientAdmin");
            Add(c.Client, "Client");
            Add(c.ClientInfo, "ClientInfo");
            Add(c.Replicated, "Replicated");
            Add(c.Saved, "Saved");
            Add(c.DeveloperOnly, "DeveloperOnly");
            Add(c.ShowInAdminUI, "ShowInAdminUI");
            Add(c.AllowRunFromServer, "AllowRunFromServer");
            return flags;
        }

        /// <summary>fullName (lowercase) → (member type or "command", "Class.member").</summary>
        private static Dictionary<string, KeyValuePair<string, string>> Sources()
        {
            var map = new Dictionary<string, KeyValuePair<string, string>>(StringComparer.OrdinalIgnoreCase);
            foreach (var asm in AppDomain.CurrentDomain.GetAssemblies().Where(UsesConsole))
            foreach (var t in TypesOf(asm))
            {
                // Without [Factory] the generator names the system after the lowercased class (e.g. AdventCalendar → adventcalendar).
                string system;
                try { system = t.GetCustomAttribute<ConsoleSystem.Factory>(false)?.Name ?? t.Name.ToLowerInvariant(); }
                catch { continue; }
                MemberInfo[] members;
                try { members = t.GetMembers(Members); }
                catch { continue; }
                foreach (var m in members)
                {
                    ConsoleVar attr;
                    try { attr = m.GetCustomAttributes(typeof(ConsoleVar), true).OfType<ConsoleVar>().FirstOrDefault(); }
                    catch { continue; }
                    if (attr == null) continue;
                    var key = system + "." + (string.IsNullOrEmpty(attr.Name) ? m.Name : attr.Name);
                    if (!map.ContainsKey(key)) map[key] = new KeyValuePair<string, string>(TypeName(m), t.FullName + "." + m.Name);
                }
            }
            return map;
        }

        private static string TypeName(MemberInfo m)
        {
            switch (m)
            {
                case FieldInfo f: return f.FieldType.Name;
                case PropertyInfo p: return p.PropertyType.Name;
                default: return "command";
            }
        }

        private static bool UsesConsole(Assembly asm)
        {
            var console = typeof(ConsoleSystem).Assembly.GetName().Name;
            try { return asm.GetName().Name == console || asm.GetReferencedAssemblies().Any(r => r.Name == console); }
            catch { return false; }
        }

        private static IEnumerable<Type> TypesOf(Assembly asm)
        {
            try { return asm.GetTypes(); }
            catch (ReflectionTypeLoadException ex) { return ex.Types.Where(t => t != null); }
            catch { return Enumerable.Empty<Type>(); }
        }
    }
}

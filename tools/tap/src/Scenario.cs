using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Reflection;
using HarmonyLib;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// Directed scenarios (porting-plan T5): `RSF_SCENARIO=<file>` runs lines `<frame> <console command>`
    /// at that many frames after server start (the frame clock under RSF_DETERMINISM, so a run repeats).
    /// Commands for building state by hand, usable from any console (repro `console` steps too):
    /// `rsf.spawn <tag> <prefab> <x> <z> [yaw] [dy]` (on the terrain), `rsf.plant <tag> <parent>
    /// <prefab> <lx> <ly> <lz>` (Spawn, then SetParent, as Planner.DoBuild), `rsf.wire <from> <out> <to> <in>`
    /// (IOEntity.ConnectTo, as WireTool.RPC_MakeConnection), `rsf.call <tag> <Method> [args…]` and
    /// `rsf.set <tag> <field> <value>` (reflection; args parse to the parameter types),
    /// `rsf.give <tag> <shortname> <amount> [customer]` (a new stack into it). Tags name
    /// entities spawned by rsf.spawn, or `#<netid>`.
    /// </summary>
    internal static class Scenario
    {
        private static readonly Dictionary<string, BaseEntity> Tags = new Dictionary<string, BaseEntity>();
        private static List<(int Frame, string Cmd)> _steps;
        private static int _next, _start = -1;

        public static void Arm()
        {
            var path = Environment.GetEnvironmentVariable("RSF_SCENARIO");
            if (string.IsNullOrEmpty(path)) return;
            _steps = new List<(int, string)>();
            foreach (var raw in File.ReadAllLines(path))
            {
                var line = raw.Trim();
                if (line.Length == 0 || line[0] == '#') continue;
                var sp = line.IndexOf(' ');
                _steps.Add((int.Parse(line.Substring(0, sp), CultureInfo.InvariantCulture), line.Substring(sp + 1).Trim()));
            }
            // stable: same-frame steps run in file order (List.Sort is not; rsf-server's scenario matches)
            _steps = _steps.OrderBy(s => s.Frame).ToList();
            Debug.Log($"[rsf-tap] scenario: {_steps.Count} steps from {path}");
        }

        /// ServerMgr.Update's postfix, every frame.
        public static void Frame()
        {
            if (_steps == null || _next >= _steps.Count) return;
            if (_start < 0)
            {
                if (!Rust.Application.isServerStarted || Rust.Application.isLoading) return;
                _start = DetClock.StartFrame >= 0 ? DetClock.StartFrame : Time.frameCount;
            }
            var f = Time.frameCount - _start;
            while (_next < _steps.Count && _steps[_next].Frame <= f)
            {
                var cmd = _steps[_next++].Cmd;
                var reply = ConsoleSystem.Run(ConsoleSystem.Option.Server.Quiet(), cmd);
                Debug.Log($"[rsf-tap] scenario f{f}: {cmd} -> {reply}");
            }
        }

        public static void Register(Action<ConsoleSystem.Command> add)
        {
            add(Cmd("spawn", "<tag> <prefab> <x> <z> [yaw] [dy]", Spawn));
            add(Cmd("plant", "<tag> <parent> <prefab> <lx> <ly> <lz>", Plant));
            add(Cmd("wire", "<from> <out> <to> <in>", Wire));
            add(Cmd("call", "<tag> <Method> [args…]", Call));
            add(Cmd("set", "<tag> <field> <value>", Set));
            add(Cmd("give", "<tag> <shortname> <amount> [customer]", Give));
        }

        /// A new stack into a player's inventory (GiveItem), a storage's `inventory` (AddItem), or with
        /// `customer` a ShopFront's customerInventory.
        private static void Give(ConsoleSystem.Arg arg)
        {
            var e = Find(arg.GetString(0));
            var def = ItemManager.FindItemDefinition(arg.GetString(1));
            if (e == null || def == null) { arg.ReplyWith("rsf.give: no " + arg.GetString(0) + "/" + arg.GetString(1)); return; }
            var item = ItemManager.Create(def, arg.GetInt(2, 1));
            bool ok;
            if (e is BasePlayer p) ok = p.inventory.GiveItem(item);
            else if (e is ShopFront sf && arg.GetString(3) == "customer") ok = item.MoveToContainer(sf.customerInventory);
            else if (e is StorageContainer sc) ok = item.MoveToContainer(sc.inventory);
            else if (e is ContainerIOEntity ce) ok = item.MoveToContainer(ce.inventory);
            else ok = false;
            if (!ok) item.Remove();
            arg.ReplyWith($"rsf.give {arg.GetString(1)} -> {ok}");
        }

        private static ConsoleSystem.Command Cmd(string name, string args, Action<ConsoleSystem.Arg> call) =>
            new ConsoleSystem.Command
            {
                Name = name, Parent = "rsf", FullName = "rsf." + name, ServerAdmin = true, Arguments = args,
                Description = "Scenario helper (tools/tap/src/Scenario.cs)", Call = call,
            };

        private static void Spawn(ConsoleSystem.Arg arg)
        {
            var tag = arg.GetString(0);
            var pos = new Vector3(arg.GetFloat(2), 0, arg.GetFloat(3));
            pos.y = TerrainMeta.HeightMap.GetHeight(pos) + arg.GetFloat(5, 0f);
            var e = GameManager.server.CreateEntity(arg.GetString(1), pos, Quaternion.Euler(0, arg.GetFloat(4, 0f), 0));
            if (e == null) { arg.ReplyWith("rsf.spawn: no prefab " + arg.GetString(1)); return; }
            e.Spawn();
            Tags[tag] = e;
            arg.ReplyWith($"rsf.spawn {tag} = {e.net.ID.Value}");
        }

        /// A child at a parent-local point, Spawned then parented as Planner.DoBuild does (seeds in planters).
        private static void Plant(ConsoleSystem.Arg arg)
        {
            var tag = arg.GetString(0);
            var parent = Find(arg.GetString(1));
            if (parent == null) { arg.ReplyWith("rsf.plant: no parent " + arg.GetString(1)); return; }
            var local = new Vector3(arg.GetFloat(3), arg.GetFloat(4), arg.GetFloat(5));
            var e = GameManager.server.CreateEntity(arg.GetString(2), parent.transform.TransformPoint(local), parent.transform.rotation);
            if (e == null) { arg.ReplyWith("rsf.plant: no prefab " + arg.GetString(2)); return; }
            e.Spawn();
            e.SetParent(parent, worldPositionStays: true);
            Tags[tag] = e;
            arg.ReplyWith($"rsf.plant {tag} = {e.net.ID.Value}");
        }

        private static void Wire(ConsoleSystem.Arg arg)
        {
            if (!(Find(arg.GetString(0)) is IOEntity from) || !(Find(arg.GetString(2)) is IOEntity to))
            {
                arg.ReplyWith("rsf.wire: not IO entities");
                return;
            }
            from.ConnectTo(to, arg.GetInt(1), arg.GetInt(3));
            arg.ReplyWith("rsf.wire ok");
        }

        private static void Call(ConsoleSystem.Arg arg)
        {
            var e = Find(arg.GetString(0));
            var name = arg.GetString(1);
            var raw = Enumerable.Range(2, Math.Max(0, (arg.Args?.Length ?? 0) - 2)).Select(i => arg.GetString(i)).ToArray();
            var m = e == null ? null : Methods(e.GetType(), name)
                .FirstOrDefault(x => x.GetParameters().Count(p => !p.IsOptional) <= raw.Length && x.GetParameters().Length >= raw.Length);
            if (m == null) { arg.ReplyWith($"rsf.call: no {name}/{raw.Length} on {arg.GetString(0)}"); return; }
            var ps = m.GetParameters();
            var values = ps.Select((p, i) => i < raw.Length ? Parse(raw[i], p.ParameterType) : p.DefaultValue).ToArray();
            var ret = m.Invoke(e, values);
            arg.ReplyWith($"rsf.call {name} -> {ret}");
        }

        private static IEnumerable<MethodInfo> Methods(Type t, string name)
        {
            for (; t != null; t = t.BaseType)
                foreach (var m in t.GetMethods(BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.DeclaredOnly))
                    if (m.Name == name) yield return m;
        }

        private static void Set(ConsoleSystem.Arg arg)
        {
            var e = Find(arg.GetString(0));
            var f = e == null ? null : AccessTools.Field(e.GetType(), arg.GetString(1));
            if (f == null) { arg.ReplyWith("rsf.set: no field " + arg.GetString(1)); return; }
            f.SetValue(e, Parse(arg.GetString(2), f.FieldType));
            arg.ReplyWith($"rsf.set {arg.GetString(1)} = {f.GetValue(e)}");
        }

        private static object Parse(string s, Type t)
        {
            if (t == typeof(string)) return s;
            if (t == typeof(bool)) return s == "1" || s.Equals("true", StringComparison.OrdinalIgnoreCase);
            if (t.IsEnum) return Enum.Parse(t, s, true);
            if (typeof(BaseEntity).IsAssignableFrom(t)) return Find(s);
            if (t == typeof(Item)) return FindItem(s);
            // an RPC body that reads no payload, sent by the tagged player
            if (t == typeof(BaseEntity.RPCMessage)) return new BaseEntity.RPCMessage { player = Find(s) as BasePlayer };
            return Convert.ChangeType(s, t, CultureInfo.InvariantCulture);
        }

        /// An Item argument `<tag>/<main|belt|wear>/<slot>` (a player's) or `<tag>/<slot>` (a storage's inventory).
        private static Item FindItem(string s)
        {
            var p = s.Split('/');
            var e = Find(p[0]);
            if (!int.TryParse(p[p.Length - 1], out var slot)) return null;
            if (e is BasePlayer pl && p.Length == 3)
                return (p[1] == "main" ? pl.inventory.containerMain : p[1] == "wear" ? pl.inventory.containerWear : pl.inventory.containerBelt)?.GetSlot(slot);
            return (e as StorageContainer)?.inventory?.GetSlot(slot);
        }

        private static BaseEntity Find(string tag)
        {
            if (tag.StartsWith("#", StringComparison.Ordinal) && ulong.TryParse(tag.Substring(1), out var id))
                return BaseNetworkable.serverEntities.Find(new NetworkableId(id)) as BaseEntity;
            return Tags.TryGetValue(tag, out var e) && e != null && !e.IsDestroyed ? e : null;
        }
    }
}

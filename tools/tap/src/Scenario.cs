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
    /// `rsf.set <tag> <field> <value>` (reflection on the entity or its other components; args parse
    /// to the parameter types, a Vector3 as `x,y,z`, a GameObject as a tag's), `rsf.give <tag> <shortname> <amount>
    /// [slot|customer]` (a new stack into it), `rsf.spawnat <tag> <prefab> <x> <y> <z> [yaw]`,
    /// `rsf.tag <tag> <Type>` (the newest entity of a
    /// type, e.g. an event's spawn). Tags name entities spawned by rsf.spawn or rsf.tag, or `#<netid>`.
    /// </summary>
    internal static class Scenario
    {
        internal static readonly Dictionary<string, BaseEntity> Tags =new Dictionary<string, BaseEntity>();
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
                foreach (var f in Frames(line.Substring(0, sp)))
                    _steps.Add((f, line.Substring(sp + 1).Trim()));
            }
            // stable: same-frame steps run in file order (List.Sort is not; rsf-server's scenario matches)
            _steps = _steps.OrderBy(s => s.Frame).ToList();
            Debug.Log($"[rsf-tap] scenario: {_steps.Count} steps from {path}");
        }

        /// `<f>` or `<from>-<to>/<step>` (every step-th frame from `from` to `to` inclusive).
        private static IEnumerable<int> Frames(string s)
        {
            int P(string x) => int.Parse(x, CultureInfo.InvariantCulture);
            var slash = s.IndexOf('/');
            if (slash < 0) return new[] { P(s) };
            var range = s.Substring(0, slash).Split('-');
            var step = P(s.Substring(slash + 1));
            return Enumerable.Range(0, (P(range[1]) - P(range[0])) / step + 1).Select(i => P(range[0]) + i * step);
        }

        /// ServerMgr.Update's postfix, every frame.
        public static void Frame()
        {
            if (_steps == null || _next >= _steps.Count) return;
            if (_start < 0)
            {
                if (!Rust.Application.isServerStarted || Rust.Application.isLoading || DetMode.Waiting) return;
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
            add(Cmd("spawnat", "<tag> <prefab> <x> <y> <z> [yaw]", SpawnAt));
            add(Cmd("plant", "<tag> <parent> <prefab> <lx> <ly> <lz>", Plant));
            add(Cmd("wire", "<from> <out> <to> <in>", Wire));
            add(Cmd("call", "<tag> <Method> [args…]", Call));
            add(Cmd("tag", "<tag> <Type>", Tag));
            add(Cmd("set", "<tag> <field> <value>", Set));
            add(Cmd("dumpio", "", ScenarioIo.Dump));
            add(Cmd("dumpev", "", ScenarioEvents.Dump));
            add(Cmd("dumptype", "<Type>", ScenarioEvents.DumpType));
            add(Cmd("dumpnpc", "", ScenarioNpcs.Dump));
            add(Cmd("reassert", "<tag> <dx> <dy> <dz> <sx> <sy> <sz>", ScenarioNpcs.Reassert));
            add(Cmd("dumplift", "<tag>", LiftTap.Dump));
            add(Cmd("deepsearefs", "", ScenarioDeepSea.Refs));
            add(Cmd("give", "<tag> <shortname> <amount> [slot|customer]", Give));
            add(Cmd("auth", "<turret> <player tag>", Auth));
            add(Cmd("hit", "<tag> <attacker> <amount> <DamageType> [bone] [gather]", ScenarioHit.Hit));
            add(Cmd("stick", "<tag> <prefab> <target> <ox> <oy> <oz> <dx> <dy> <dz>", ScenarioStick.Stick));
            ScenarioInput.Register(add, Cmd);
            ScenarioBoat.Register(add, Cmd);
            ScenarioBoatBody.Register(add, Cmd);
            ScenarioBoatPieces.Register(add, Cmd);
            ScenarioHorse.Register(add, Cmd);
            ScenarioTrain.Register(add, Cmd);
            ScenarioRpc.Register(add, Cmd);
            ScenarioParse.Register(add, Cmd);
            ScenarioTalk.Register(add, Cmd);
            ScenarioPhys.Register(add, Cmd);
            ScenarioPlayers.Register(add, Cmd);
        }

        /// The player's userID into the turret's `authorizedPlayers` (AddSelfAuthorize without
        /// its online/build checks) or a code lock's `whitelistPlayers` (as entering its code).
        private static void Auth(ConsoleSystem.Arg arg)
        {
            var target = Find(arg.GetString(0));
            if (target is CodeLock lk && Find(arg.GetString(1)) is BasePlayer lp)
            {
                lk.whitelistPlayers.Add(lp.userID);
                arg.ReplyWith($"rsf.auth {lp.userID}");
                return;
            }
            if (!(target is AutoTurret t) || !(Find(arg.GetString(1)) is BasePlayer p))
            {
                arg.ReplyWith("rsf.auth: no turret, code lock or player");
                return;
            }
            var set = (HashSet<ulong>)AccessTools.Field(typeof(AutoTurret), "authorizedPlayers").GetValue(t);
            set.Add(p.userID);
            t.SendNetworkUpdate();
            arg.ReplyWith($"rsf.auth {p.userID}");
        }

        /// A new stack into a player's inventory (GiveItem), with `customer` a ShopFront's
        /// customerInventory, `input` a Mailbox's InputContainer, else the entity's `inventory` (`Item.MoveToContainer`, slot -1: any).
        private static void Give(ConsoleSystem.Arg arg)
        {
            var e = Find(arg.GetString(0));
            var def = ItemManager.FindItemDefinition(arg.GetString(1));
            if (e == null || def == null) { arg.ReplyWith("rsf.give: no " + arg.GetString(0) + "/" + arg.GetString(1)); return; }
            var item = ItemManager.Create(def, arg.GetInt(2, 1));
            bool ok;
            if (e is BasePlayer p) ok = p.inventory.GiveItem(item);
            else if (e is ShopFront sf && arg.GetString(3) == "customer") ok = item.MoveToContainer(sf.customerInventory);
            else if (e is BaseModularVehicle mv) ok = mv.TryAddModule(item, arg.GetInt(3, -1));
            else if (e is Mailbox mb && arg.GetString(3) == "input") ok = item.MoveToContainer(mb.InputContainer);            else if (e is IItemContainerEntity ic && ic.inventory != null) ok = item.MoveToContainer(ic.inventory, arg.GetInt(3, -1));
            else if (e is PowergridFuseBox fb) ok = item.MoveToContainer((ItemContainer)AccessTools.Field(typeof(PowergridFuseBox), "inventory").GetValue(fb), arg.GetInt(3, -1));
            else if (e is ItemBasedFlowRestrictor fr) ok = item.MoveToContainer((ItemContainer)AccessTools.Field(typeof(ItemBasedFlowRestrictor), "inventory").GetValue(fr), arg.GetInt(3, -1));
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
            SpawnTagged(arg, "rsf.spawn", tag, pos, arg.GetFloat(4, 0f));
        }

        /// `rsf.spawnat`: at an absolute point (under the terrain: the train tunnels).
        private static void SpawnAt(ConsoleSystem.Arg arg)
        {
            var pos = new Vector3(arg.GetFloat(2), arg.GetFloat(3), arg.GetFloat(4));
            SpawnTagged(arg, "rsf.spawnat", arg.GetString(0), pos, arg.GetFloat(5, 0f));
        }

        private static void SpawnTagged(ConsoleSystem.Arg arg, string cmd, string tag, Vector3 pos, float yaw)
        {
            var e = GameManager.server.CreateEntity(arg.GetString(1), pos, Quaternion.Euler(0, yaw, 0));
            if (e == null) { arg.ReplyWith($"{cmd}: no prefab " + arg.GetString(1)); return; }
            e.Spawn();
            Tags[tag] = e;
            arg.ReplyWith($"{cmd} {tag} = {e.net.ID.Value}");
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
            // the entity's methods first, then its other components' (PatrolHelicopterAI)
            var targets = e == null ? Enumerable.Empty<Component>() : new Component[] { e }.Concat(e.GetComponents<MonoBehaviour>().Where(c => c != e));
            var (m, owner) = targets
                .SelectMany(c => Methods(c.GetType(), name).Select(x => (x, c)))
                .FirstOrDefault(t => t.x.GetParameters().Count(p => !p.IsOptional) <= raw.Length && t.x.GetParameters().Length >= raw.Length);
            if (m == null) { arg.ReplyWith($"rsf.call: no {name}/{raw.Length} on {arg.GetString(0)}"); return; }
            var ps = m.GetParameters();
            var values = ps.Select((p, i) => i < raw.Length ? Parse(raw[i], p.ParameterType) : p.DefaultValue).ToArray();
            var ret = m.Invoke(owner, values);
            arg.ReplyWith($"rsf.call {name} -> {ret}");
        }

        /// The newest (highest net id) live entity of C# type `Type` (an event's spawn) under `tag`.
        /// With `<x> <y> <z>`: the one nearest that point instead (a static world entity).
        private static void Tag(ConsoleSystem.Arg arg)
        {
            var all = BaseNetworkable.serverEntities.OfType<BaseEntity>()
                .Where(x => !x.IsDestroyed && x.GetType().Name == arg.GetString(1));
            var near = (arg.Args?.Length ?? 0) >= 5 ? new Vector3(arg.GetFloat(2), arg.GetFloat(3), arg.GetFloat(4)) : (Vector3?)null;
            var e = near is Vector3 at
                ? all.OrderBy(x => Vector3.Distance(x.transform.position, at)).FirstOrDefault()
                : all.OrderByDescending(x => x.net.ID.Value).FirstOrDefault();
            if (e == null) { arg.ReplyWith("rsf.tag: no " + arg.GetString(1)); return; }
            Tags[arg.GetString(0)] = e;
            arg.ReplyWith($"rsf.tag {arg.GetString(0)} = {e.net.ID.Value}");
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
            // the entity's field first, then its other components' (PuzzleReset)
            var targets = e == null ? Enumerable.Empty<Component>() : new Component[] { e }.Concat(e.GetComponents<MonoBehaviour>().Where(c => c != e));
            var (f, owner) = targets.Select(c => (AccessTools.Field(c.GetType(), arg.GetString(1)), c)).FirstOrDefault(t => t.Item1 != null);
            if (f == null) { arg.ReplyWith("rsf.set: no field " + arg.GetString(1)); return; }
            f.SetValue(owner, Parse(arg.GetString(2), f.FieldType));
            arg.ReplyWith($"rsf.set {arg.GetString(1)} = {f.GetValue(owner)}");
        }

        private static object Parse(string s, Type t)
        {
            if (t == typeof(string)) return s;
            if (t == typeof(bool)) return s == "1" || s.Equals("true", StringComparison.OrdinalIgnoreCase);
            if (t.IsEnum) return Enum.Parse(t, s, true);
            if (typeof(BaseEntity).IsAssignableFrom(t)) return Find(s);
            // a trigger's enter (BaseTrap.ObjectEntered): the tagged entity's GameObject
            if (t == typeof(GameObject)) return Find(s)?.gameObject;
            if (t == typeof(Item)) return FindItem(s);
            // UpdateActiveItem's argument: the item's uid
            if (t == typeof(ItemId)) return FindItem(s)?.uid ?? default(ItemId);
            if (t == typeof(HitInfo) && s == "null") return null;
            if (t == typeof(BaseEntity.RPCMessage)) return ScenarioRpcBody.Message(s);
            // a list the method fills (FindFoodTroughs' results)
            if (s == "[]" && t.IsGenericType && t.GetGenericTypeDefinition() == typeof(List<>)) return Activator.CreateInstance(t);
            if (t == typeof(Vector3))
            {
                var c = s.Split(',').Select(x => float.Parse(x, CultureInfo.InvariantCulture)).ToArray();
                return new Vector3(c[0], c[1], c[2]);
            }
            if (t == typeof(Quaternion))
            {
                var c = s.Split(',').Select(x => float.Parse(x, CultureInfo.InvariantCulture)).ToArray();
                return new Quaternion(c[0], c[1], c[2], c[3]);
            }
            return Convert.ChangeType(s, t, CultureInfo.InvariantCulture);
        }

        /// An Item argument `<tag>/<main|belt|wear>/<slot>` (a player's), `<tag>/<slot>` (a storage's inventory, a modular
        /// car's module items) or `<tag>/chassis/<slot>` (its chassis item).
        internal static Item FindItem(string s)
        {
            var p = s.Split('/');
            var e = Find(p[0]);
            if (!int.TryParse(p[p.Length - 1], out var slot)) return null;
            if (e is BasePlayer pl && p.Length == 3)
                return (p[1] == "main" ? pl.inventory.containerMain : p[1] == "wear" ? pl.inventory.containerWear : pl.inventory.containerBelt)?.GetSlot(slot);
            if (e is BaseModularVehicle mv) return (p.Length == 3 ? mv.Inventory.ChassisContainer : mv.Inventory.ModuleContainer).GetSlot(slot);
            return (e as StorageContainer)?.inventory?.GetSlot(slot);
        }

        internal static BaseEntity Find(string tag)
        {
            if (tag.StartsWith("#", StringComparison.Ordinal) && ulong.TryParse(tag.Substring(1), out var id))
                return BaseNetworkable.serverEntities.Find(new NetworkableId(id)) as BaseEntity;
            return Tags.TryGetValue(tag, out var e) && e != null && !e.IsDestroyed ? e : null;
        }
    }
}

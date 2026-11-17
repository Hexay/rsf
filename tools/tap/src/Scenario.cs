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
            add(Cmd("spawnat", "<tag> <prefab> <x> <y> <z> [yaw]", SpawnAt));
            add(Cmd("plant", "<tag> <parent> <prefab> <lx> <ly> <lz>", Plant));
            add(Cmd("wire", "<from> <out> <to> <in>", Wire));
            add(Cmd("call", "<tag> <Method> [args…]", Call));
            add(Cmd("tag", "<tag> <Type>", Tag));
            add(Cmd("set", "<tag> <field> <value>", Set));
            add(Cmd("dumpio", "", DumpIo));
            add(Cmd("dumpev", "", ScenarioEvents.Dump));
            add(Cmd("dumptype", "<Type>", ScenarioEvents.DumpType));
            add(Cmd("dumpnpc", "", ScenarioNpcs.Dump));
            add(Cmd("give", "<tag> <shortname> <amount> [slot|customer]", Give));
            add(Cmd("auth", "<turret> <player tag>", Auth));
            add(Cmd("hit", "<tag> <attacker> <amount> <DamageType> [bone]", ScenarioHit.Hit));
            ScenarioInput.Register(add, Cmd);
            ScenarioBoat.Register(add, Cmd);
        }

        /// The player's userID into the turret's `authorizedPlayers` (AddSelfAuthorize without
        /// its online/build checks).
        private static void Auth(ConsoleSystem.Arg arg)
        {
            if (!(Find(arg.GetString(0)) is AutoTurret t) || !(Find(arg.GetString(1)) is BasePlayer p))
            {
                arg.ReplyWith("rsf.auth: no turret or player");
                return;
            }
            var set = (HashSet<ulong>)AccessTools.Field(typeof(AutoTurret), "authorizedPlayers").GetValue(t);
            set.Add(p.userID);
            t.SendNetworkUpdate();
            arg.ReplyWith($"rsf.auth {p.userID}");
        }

        private static string Hex(Vector3 v) => $"0x{Bits(v.x):x8} 0x{Bits(v.y):x8} 0x{Bits(v.z):x8}";

        /// `[rsf-tap] ent <tag> <type> <pos> <rot xyzw> <health|-> <eyes|-> <userID|->` (bits), or
        /// `[rsf-tap] ent <tag> gone`.
        private static void DumpEnt(string tag, BaseEntity e)
        {
            if (e == null || e.IsDestroyed) { Debug.Log($"[rsf-tap] ent {tag} gone"); return; }
            var r = e.transform.rotation;
            var health = e is BaseCombatEntity c ? $"0x{Bits(c.health):x8}" : "-";
            var p = e as BasePlayer;
            var eyes = p != null && p.eyes != null ? Hex(p.eyes.position) : "- - -";
            Debug.Log($"[rsf-tap] ent {tag} {e.GetType().Name} {Hex(e.transform.position)} 0x{Bits(r.x):x8} 0x{Bits(r.y):x8} 0x{Bits(r.z):x8} 0x{Bits(r.w):x8} {health} {eyes} {(p != null ? p.userID.ToString() : "-")}");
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
            else if (e is Mailbox mb && arg.GetString(3) == "input") ok = item.MoveToContainer(mb.InputContainer);            else if (e is IItemContainerEntity ic && ic.inventory != null) ok = item.MoveToContainer(ic.inventory, arg.GetInt(3, -1));
            else if (e is PowergridFuseBox fb) ok = item.MoveToContainer((ItemContainer)AccessTools.Field(typeof(PowergridFuseBox), "inventory").GetValue(fb), arg.GetInt(3, -1));
            else if (e is ItemBasedFlowRestrictor fr) ok = item.MoveToContainer((ItemContainer)AccessTools.Field(typeof(ItemBasedFlowRestrictor), "inventory").GetValue(fr), arg.GetInt(3, -1));
            else ok = false;
            if (!ok) item.Remove();
            arg.ReplyWith($"rsf.give {arg.GetString(1)} -> {ok}");
        }

        private static uint Bits(float f) => BitConverter.ToUInt32(BitConverter.GetBytes(f), 0);

        /// `[rsf-tap] turret <tag> <aimDir x y z bits> <target net id> <totalAmmo> <magazine contents>`.
        private static void DumpTurret(string tag, AutoTurret t)
        {
            var total = AccessTools.Field(typeof(AutoTurret), "totalAmmo");
            var gun = t.GetAttachedWeapon();
            var target = t.target == null ? 0UL : t.target.net.ID.Value;
            var a = t.aimDir;
            var want = (Vector3)AccessTools.Field(typeof(AutoTurret), "targetAimDir").GetValue(t);
            var r = t.transform.rotation;
            Debug.Log($"[rsf-tap] turret {tag} 0x{Bits(a.x):x8} 0x{Bits(a.y):x8} 0x{Bits(a.z):x8} {target} {total.GetValue(t)} {(gun == null ? -1 : gun.primaryMagazine.contents)}"
                + $" want 0x{Bits(want.x):x8} 0x{Bits(want.y):x8} 0x{Bits(want.z):x8} rot 0x{Bits(r.x):x8} 0x{Bits(r.y):x8} 0x{Bits(r.z):x8} 0x{Bits(r.w):x8}");
        }

        /// One `[rsf-tap] io <tag> <type> <currentEnergy> <flags> <rustWattSeconds bits>` line per live
        /// tagged IO entity (the world check: docs/net/PROBES.md § World check).
        private static void DumpIo(ConsoleSystem.Arg arg)
        {
            var n = 0;
            var energy = AccessTools.Field(typeof(IOEntity), "currentEnergy");
            foreach (var kv in Tags.OrderBy(k => k.Key, StringComparer.Ordinal))
            {
                DumpEnt(kv.Key, kv.Value);
                if (!(kv.Value is IOEntity io) || io.IsDestroyed) continue;
                var charge = io is ElectricBattery b ? b.rustWattSeconds : 0f;
                var bits = BitConverter.ToUInt32(BitConverter.GetBytes(charge), 0);
                Debug.Log($"[rsf-tap] io {kv.Key} {io.GetType().Name} {energy.GetValue(io)} {(int)io.flags} 0x{bits:x8}");
                if (io is AutoTurret t) DumpTurret(kv.Key, t);
                n++;
            }
            arg.ReplyWith($"rsf.dumpio {n}");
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
            // an RPC body that reads no payload, sent by the tagged player
            if (t == typeof(BaseEntity.RPCMessage)) return new BaseEntity.RPCMessage { player = Find(s) as BasePlayer };
            if (t == typeof(Vector3))
            {
                var c = s.Split(',').Select(x => float.Parse(x, CultureInfo.InvariantCulture)).ToArray();
                return new Vector3(c[0], c[1], c[2]);
            }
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

        internal static BaseEntity Find(string tag)
        {
            if (tag.StartsWith("#", StringComparison.Ordinal) && ulong.TryParse(tag.Substring(1), out var id))
                return BaseNetworkable.serverEntities.Find(new NetworkableId(id)) as BaseEntity;
            return Tags.TryGetValue(tag, out var e) && e != null && !e.IsDestroyed ? e : null;
        }
    }
}

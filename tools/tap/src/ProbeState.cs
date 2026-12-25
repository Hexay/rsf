using System;
using System.Collections;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text;
using HarmonyLib;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// Vector probes' state snapshots (docs/net/PROBES.md § Vectors): taken at entry (`pre`) and exit
    /// (`post`) of a probed call — the `state` paths of every node of the object graph reached from
    /// `this` over the `graph` edge paths, the `statics`, and at entry the clocks and Random state.
    /// </summary>
    internal sealed class VectorSpec
    {
        public (string Key, string[] Members, string Base)[] State;
        public string[][] Graph;
        public (string Key, Func<object> Get)[] Statics;
        public Func<object>[] Roots;
        public ProbeSphere Sphere;
        public bool Clock, Rng, Invokes, Save;

        public const int MaxNodes = 64;

        public static VectorSpec Bind(ProbeSpec s)
        {
            if (!s.IsVector) return null;
            string Rel(string p) => p.StartsWith("this.", StringComparison.Ordinal) ? p.Substring(5) : p;
            return new VectorSpec
            {
                State = s.State.Select(Rel).Select(p => p.StartsWith("@", StringComparison.Ordinal)
                    ? (p, (string[])null, p.Substring(1)) : (p, p.Split('.'), (string)null)).ToArray(),
                Graph = s.Graph.Select(Rel).Select(p => p.Split('.')).ToArray(),
                Statics = s.Statics.Select(p => (p, ProbeValue.Static(p) ?? Missing(p))).ToArray(),
                Roots = s.Roots.Select(p => ProbeValue.Static(p) ?? Missing(p)).ToArray(),
                Sphere = ProbeSphere.Bind(s.Sphere),
                Clock = s.Clock,
                Rng = s.Rng,
                Invokes = s.Invokes,
                Save = s.Save,
            };
        }

        private static Func<object> Missing(string p)
        {
            Debug.LogWarning("[rsf-tap] probe static missing: " + p);
            return () => new Unrecorded(p, "no such static");
        }
    }

    internal sealed class RefEq : IEqualityComparer<object>
    {
        public static readonly RefEq Instance = new RefEq();
        public new bool Equals(object a, object b) => ReferenceEquals(a, b);
        public int GetHashCode(object o) => System.Runtime.CompilerServices.RuntimeHelpers.GetHashCode(o);
    }

    internal static class ProbeState
    {
        /// Appends `,"<label>":{…}` for the graph reached from `roots`; returns its nodes. Entry fills
        /// `ids` with each live node's net id, exit writes those for nodes the call killed (Kill drops `net`).
        public static List<object> Snapshot(StringBuilder sb, VectorSpec v, IEnumerable<object> roots, object self, object[] args, string label, bool entry, Dictionary<object, ulong> ids)
        {
            sb.Append(",\"").Append(label).Append("\":{\"nodes\":[");
            var inv = v.Invokes ? InvokeIndex() : null;
            var nodes = Reach(v, roots);
            for (var i = 0; i < nodes.Count; i++)
            {
                if (i > 0) sb.Append(',');
                Node(sb, v, nodes[i], inv, ids, entry, root: i == 0);
            }
            sb.Append("],\"s\":{");
            var first = true;
            foreach (var (key, get) in v.Statics) ProbeValue.Field(sb, ref first, key, get());
            if (v.Sphere != null) ProbeValue.Field(sb, ref first, v.Sphere.Key, v.Sphere.Walk(self, args));
            sb.Append('}');
            if (entry && v.Clock)
            {
                // [Time.time, realtimeSinceStartup (the frame clock under RSF_DETERMINISM), frameCount]
                sb.Append(",\"clk\":[");
                ProbeValue.Append(sb, Time.time);
                sb.Append(',');
                ProbeValue.Append(sb, DetMode.Armed ? DetClock.Realtime() : Time.realtimeSinceStartup);
                sb.Append(',').Append(DetClock.FrameCount()).Append(']');
                // Unity's own realtimeSinceStartup: wall-clock stamps (AIMemoryBank, AIBrainSenses) read it under det mode too
                sb.Append(",\"rrt\":");
                ProbeValue.Append(sb, Time.realtimeSinceStartup);
                sb.Append(",\"dt\":");
                ProbeValue.Append(sb, Time.deltaTime);
                // fixed-step phase: vanilla's steps fall at k/16 + 1/32 (a Time.time pair alone can't say)
                sb.Append(",\"fxt\":");
                ProbeValue.Append(sb, Time.fixedTime);
                // Time.time's double: `clk` holds only its float
                sb.Append(",\"tdbl\":");
                ProbeValue.Append(sb, Time.timeAsDouble);
            }
            // the pooled PlayerNameIDs the call may take, after this snapshot's own saves: a pooled one saves `username` as ""
            if (entry && v.Save)
                sb.Append(",\"names\":").Append(Facepunch.Pool.Directory.TryGetValue(typeof(ProtoBuf.PlayerNameID), out var names) ? names.ItemsInStack : 0);
            if (v.Rng) sb.Append(",\"rng\":").Append(RandTap.Ints(UnityEngine.Random.state));
            sb.Append('}');
            return nodes;
        }

        /// Entry roots: `self`, entity args and a HitInfo's entities; a static fn's graph starts at the entities its
        /// statics hold (a queue's members). Exit passes the entry's nodes back in, since the fn
        /// may have emptied those statics or cut those edges.
        public static IEnumerable<object> Roots(VectorSpec v, object self, object[] args)
        {
            if (self != null) yield return self;
            // a component `this` (PatrolHelicopterAI, HelicopterTurret): its host entity rebuilds it
            if (self is Component c && ProbeLocate.Host(c) is BaseEntity host) yield return host;
            // a plain object's (an AI state, an event): the record's `ent` names it, so it must be a node
            else if (self != null && ProbeTargets.OwnerOf(self) is BaseNetworkable owner && !ReferenceEquals(owner, self)) yield return owner;
            foreach (var a in args)
                if (a is BaseNetworkable || ProbeItem.Is(a)) yield return a;
                else if (a is BaseEntity.RPCMessage m && m.player != null) yield return m.player;
                else if (ProbeSave.Viewer(a) is BaseNetworkable viewer) yield return viewer;
                else if (a is HitInfo h)
                    foreach (var e in ProbeHit.Roots(h))
                        yield return e;
            if (v.Sphere != null)
                foreach (var e in v.Sphere.Walk(self, args))
                    yield return e;
            foreach (var r in v.Roots)
                foreach (var t in Targets(r()))
                    yield return t;
            if (self == null && v.Graph.Length > 0)
                foreach (var s in v.Statics)
                    foreach (var t in Targets(s.Get()))
                        yield return t;
        }

        private static List<object> Reach(VectorSpec v, IEnumerable<object> roots)
        {
            var nodes = new List<object>();
            var seen = new HashSet<object>(RefEq.Instance);
            foreach (var r in roots)
                if (nodes.Count < VectorSpec.MaxNodes && seen.Add(r)) nodes.Add(r);
            for (var i = 0; i < nodes.Count && nodes.Count < VectorSpec.MaxNodes; i++)
            {
                foreach (var next in ProbeItem.Edges(nodes[i]))
                    if (next != null && nodes.Count < VectorSpec.MaxNodes && seen.Add(next)) nodes.Add(next);
                // a bench can't place an entity on a bone of a parent it doesn't have
                if (v.Save && nodes[i] is BaseEntity child && child.parentBone != 0 && child.GetParentEntity() is BaseEntity parent && nodes.Count < VectorSpec.MaxNodes && seen.Add(parent))
                    nodes.Add(parent);
                foreach (var edge in v.Graph)
                    foreach (var next in Targets(ProbeValue.Walk(nodes[i], edge, 0)))
                    {
                        if (nodes.Count < VectorSpec.MaxNodes && seen.Add(next)) nodes.Add(next);
                        // a component reached over an edge needs its host built too
                        if (next is Component c && ProbeLocate.Host(c) is BaseEntity host && nodes.Count < VectorSpec.MaxNodes && seen.Add(host))
                            nodes.Add(host);
                    }
            }
            return nodes;
        }

        /// An edge value: an entity, a component of one, a net id, or a list of those.
        private static IEnumerable<object> Targets(object o)
        {
            switch (o)
            {
                case null: yield break;
                case BaseNetworkable n:
                    // A prefab template (`_prefab`, LookupPrefab's cache) is no world entity: no net, never built.
                    if (IsPrefabTemplate(n)) yield break;
                    // Killed but not yet gone (DoServerDestroy's cascade) still answers IORef.Get().
                    yield return n;
                    yield break;
                case Transform _: yield break;
                case Item _:
                case ItemContainer _:
                    yield return o;
                    yield break;
                case Component c:
                    if (ProbeLocate.Host(c) != null) yield return c;
                    yield break;
                case ulong id:
                    if (id == 0) yield break;
                    var e = BaseNetworkable.serverEntities.Find(new NetworkableId(id));
                    if (e != null) yield return e;
                    yield break;
                case IDictionary dict:
                    foreach (var item in dict.Values)
                        foreach (var t in Targets(item))
                            yield return t;
                    yield break;
                case IEnumerable list when !(o is string):
                    foreach (var item in list)
                        foreach (var t in Targets(item))
                            yield return t;
                    yield break;
                case IEntityRef r:
                    var refd = BaseNetworkable.serverEntities.Find(r.uid);
                    if (refd != null) yield return refd;
                    yield break;
                case ValueType v when !(v is ulong):
                    var inner = ProbeValue.Unwrap(v);
                    if (inner is ulong)
                        foreach (var t in Targets(inner))
                            yield return t;
                    yield break;
            }
        }

        private static readonly AccessTools.FieldRef<GameManager, PrefabPreProcess> PreProcessed =
            AccessTools.FieldRefAccess<GameManager, PrefabPreProcess>("preProcessed");
        private static readonly AccessTools.FieldRef<PrefabPreProcess, Dictionary<string, GameObject>> PrefabList =
            AccessTools.FieldRefAccess<PrefabPreProcess, Dictionary<string, GameObject>>("prefabList");

        /// `n` is the server GameManager's preprocessed prefab for its prefab id (LookupPrefab's answer).
        private static bool IsPrefabTemplate(BaseNetworkable n)
        {
            if (n.net != null) return false;
            var pre = GameManager.server == null ? null : PreProcessed(GameManager.server);
            var name = StringPool.Get(n.prefabID);
            return pre != null && !string.IsNullOrEmpty(name) && PrefabList(pre).TryGetValue(name, out var go)
                && go != null && ReferenceEquals(go.ToBaseEntity(), n);
        }

        private static void Id(StringBuilder sb, BaseNetworkable n, Dictionary<object, ulong> ids, bool entry)
        {
            if (n != null && n.net != null && entry) ids[n] = n.net.ID.Value;
            if (n != null && n.net == null && !entry && ids.TryGetValue(n, out var id)) sb.Append(id.ToString(CultureInfo.InvariantCulture));
            else ProbeValue.NetId(sb, n);
        }

        private static void Node(StringBuilder sb, VectorSpec v, object o, Dictionary<Behaviour, List<string>> inv, Dictionary<object, ulong> ids, bool entry, bool root)
        {
            sb.Append("{\"id\":");
            Id(sb, o as BaseNetworkable, ids, entry);
            sb.Append(",\"type\":");
            ProbeValue.Str(sb, o.GetType().Name);
            if (o is Component c && ProbeLocate.Host(c) is BaseEntity host)
            {
                sb.Append(",\"host\":");
                Id(sb, host, ids, entry);
                var at = ProbeLocate.Path(host, c);
                if (at != null)
                {
                    sb.Append(",\"at\":");
                    ProbeValue.Str(sb, at);
                }
            }
            sb.Append(",\"v\":{");
            var first = true;
            var written = new HashSet<string>();
            foreach (var (name, value) in ProbeItem.Fields(o))
                if (written.Add(name)) ProbeValue.Field(sb, ref first, name, value);
            // what the bench builds an entity from when its save is missing or fails (vector/scope.rs build_nodes)
            if (v.Save && o is BaseEntity ent && ent != null)
            {
                written.UnionWith(new[] { "prefabID", "transform.position", "transform.rotation" });
                ProbeValue.Field(sb, ref first, "prefabID", ent.prefabID);
                ProbeValue.Field(sb, ref first, "transform.position", ent.transform.position);
                ProbeValue.Field(sb, ref first, "transform.rotation", ent.transform.rotation);
            }
            foreach (var (key, members, baseName) in v.State)
            {
                if (baseName != null)
                {
                    foreach (var (name, value) in ProbeValue.Fields(o, baseName))
                        if (written.Add(name)) ProbeValue.Field(sb, ref first, name, value);
                    continue;
                }
                if (!written.Add(key)) continue;
                // every path runs on every node: another type's is left out, but on the first node it is a mistake to show
                if (!root && !ProbeValue.Applies(o.GetType(), members[0])) continue;
                ProbeValue.Field(sb, ref first, key, ProbeValue.Walk(o, members, 0));
            }
            sb.Append('}');
            if (v.Save && o is BaseNetworkable n)
            {
                if (n.IsDestroyed || n.net == null) sb.Append(",\"destroyed\":true");
                else
                {
                    // Save before ServerInit can throw (LivestockAnimal's timers); see docs/net/PROBES.md (save_error).
                    string save = null, err = null;
                    try { save = EntitySave.Base64(n); }
                    catch (Exception e) { err = e.GetType().Name; }
                    if (save != null)
                    {
                        sb.Append(",\"save\":\"").Append(save).Append("\",\"save_rt\":");
                        ProbeValue.Append(sb, EntitySave.RealTime);
                    }
                    else sb.Append(",\"save_error\":\"").Append(err).Append('"');
                }
            }
            if (inv != null)
            {
                sb.Append(",\"inv\":");
                ProbeValue.Append(sb, o is Behaviour b && inv.TryGetValue(b, out var names) ? names : new List<string>());
            }
            sb.Append('}');
        }

        private static readonly AccessTools.FieldRef<InvokeHandlerBase<InvokeHandler>, ListDictionary<InvokeAction, float>> Cur =
            AccessTools.FieldRefAccess<InvokeHandlerBase<InvokeHandler>, ListDictionary<InvokeAction, float>>("curList");
        private static readonly AccessTools.FieldRef<InvokeHandlerBase<InvokeHandler>, ListHashSet<InvokeAction>> Adds =
            AccessTools.FieldRefAccess<InvokeHandlerBase<InvokeHandler>, ListHashSet<InvokeAction>>("addList");
        private static readonly AccessTools.FieldRef<InvokeHandlerBase<InvokeHandler>, ListHashSet<InvokeAction>> Dels =
            AccessTools.FieldRefAccess<InvokeHandlerBase<InvokeHandler>, ListHashSet<InvokeAction>>("delList");

        /// Pending invokes per sender, as IsInvoking sees them: (current ∪ queued adds) − queued removes;
        /// method names sorted (the handler's list order is not state the callee can read).
        private static Dictionary<Behaviour, List<string>> InvokeIndex()
        {
            var res = new Dictionary<Behaviour, List<string>>();
            var h = SingletonComponent<InvokeHandler>.Instance;
            if (h == null) return res;
            var dels = Dels(h);
            void Add(InvokeAction a)
            {
                if (a.sender == null || a.action == null || dels.Contains(a)) return;
                if (!res.TryGetValue(a.sender, out var l)) res[a.sender] = l = new List<string>();
                var name = a.action.Method.Name;
                if (!l.Contains(name)) l.Add(name);
            }
            foreach (var a in Cur(h).Keys) Add(a);
            foreach (var a in Adds(h)) Add(a);
            foreach (var l in res.Values) l.Sort(StringComparer.Ordinal);
            return res;
        }
    }
}

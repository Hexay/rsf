using System;
using System.Collections.Generic;
using System.IO;
using System.Text;

namespace Rsf.Tap
{
    internal sealed class ProbeSpec
    {
        public string Fn;
        /// null = every simple-typed parameter (docs/net/PROBES.md).
        public string[] Args;
        public string[] Watch = Array.Empty<string>();
        public bool Ret;
        /// Records per second (det runs: det-clock seconds, i.e. frames), 0 = no cap; past it the second's rest is a `capped` marker.
        public int Cap;
        /// Records per arm, 0 = no limit (`max`, passive capture: docs/net/PROBES.md § Caps).
        public int Max;
        /// Vector probes (docs/net/PROBES.md § Vectors): `pre`/`post` snapshots of these paths off each
        /// graph node (`this` first), of the `graph` edge paths' entities, and of `statics`.
        public string[] State = Array.Empty<string>();
        public string[] Graph = Array.Empty<string>();
        public string[] Statics = Array.Empty<string>();
        /// Statics whose entities also seed the graph (e.g. RF listeners a broadcaster reaches).
        public string[] Roots = Array.Empty<string>();
        /// `["<Type>", "<radius member of this>"]`: what `Query.Server.GetInSphere<Type>` walks round `this`, or `["grid", "<static SparseGrid>"[, "<expand>"]]` (ProbeSphere).
        public string[] Sphere = Array.Empty<string>();
        public bool Clock, Rng, Invokes;
        /// Each entity node carries its disk save (`save`, base64 ProtoBuf.Entity).
        public bool Save;
        /// Also probe every subclass override, each under its own `Type.Method`.
        public bool Overrides;
        /// Copy the vector keys from an earlier probe's `fn`.
        public string Like;
        public ProbeWhen When;
        /// Managed caller frames to record (`stack`), 0 = none.
        public int Stack;
        /// Records only while a call of this probed fn is in flight (`within`).
        public string Within;
        /// Writes a call only when its `ret` differs from that entity's last written one (`changes`).
        public bool Changes;
        /// Stamps `f` (Time.frameCount) and `tt` (Time.time bits) for `replay calldiff` (`frame`).
        public bool Frame;
        public bool IsVector => State.Length > 0 || Statics.Length > 0 || Clock || Rng || Save;
    }

    /// <summary>
    /// The TOML subset data/probes.toml uses: `[[probe]]` tables of `key = "s" | true | false | ["s", …]`,
    /// `#` comments, values may span lines. Anything else is an error.
    /// </summary>
    internal static class ProbeConfig
    {
        public static List<ProbeSpec> Load(string path) => Parse(File.ReadAllText(path));

        public static List<ProbeSpec> Parse(string text)
        {
            var tok = Tokenize(text);
            var specs = new List<ProbeSpec>();
            ProbeSpec cur = null;
            var i = 0;
            string Next() => i < tok.Count ? tok[i++] : throw new FormatException("probes: unexpected end");
            void Expect(string s) { var t = Next(); if (t != s) throw new FormatException($"probes: expected {s}, got {t}"); }
            while (i < tok.Count)
            {
                var t = Next();
                if (t == "[")
                {
                    Expect("["); Expect("probe"); Expect("]"); Expect("]");
                    specs.Add(cur = new ProbeSpec());
                    continue;
                }
                if (cur == null) throw new FormatException($"probes: `{t}` outside a [[probe]] table");
                Expect("=");
                var v = Next();
                switch (t)
                {
                    case "fn": cur.Fn = Str(v); break;
                    case "ret": cur.Ret = Bool(v, "ret"); break;
                    case "args": cur.Args = Array(v); break;
                    case "watch": cur.Watch = Array(v); break;
                    case "cap": cur.Cap = Count(v, "cap"); break;
                    case "max": cur.Max = Count(v, "max"); break;
                    case "stack": cur.Stack = Count(v, "stack"); break;
                    case "when": cur.When = When(v); break;
                    case "within": cur.Within = Str(v); break;
                    case "changes": cur.Changes = Bool(v, "changes"); break;
                    case "frame": cur.Frame = Bool(v, "frame"); break;
                    case "callees":
                    case "callers": throw new FormatException($"probes: {cur.Fn}: {t}: expand first (botfarm probes-expand)");
                    case "state": cur.State = Array(v); break;
                    case "graph": cur.Graph = Array(v); break;
                    case "statics": cur.Statics = Array(v); break;
                    case "roots": cur.Roots = Array(v); break;
                    case "sphere": cur.Sphere = Array(v); break;
                    case "clock": cur.Clock = Bool(v, "clock"); break;
                    case "rng": cur.Rng = Bool(v, "rng"); break;
                    case "invokes": cur.Invokes = Bool(v, "invokes"); break;
                    case "save": cur.Save = Bool(v, "save"); break;
                    case "overrides": cur.Overrides = Bool(v, "overrides"); break;
                    case "like": cur.Like = Str(v); break;
                    // ours' keys (rsf-server probe::Spec)
                    case "tags": Array(v); break;
                    case "auto": Bool(v, "auto"); break;
                    default: throw new FormatException("probes: unknown key " + t);
                }
            }
            foreach (var s in specs)
            {
                if (s.Like == null) continue;
                var src = specs.Find(o => o.Fn == s.Like) ?? throw new FormatException($"probes: like = {s.Like}: no such probe");
                s.State = src.State; s.Graph = src.Graph; s.Statics = src.Statics; s.Roots = src.Roots; s.Sphere = src.Sphere;
                s.Clock = src.Clock; s.Rng = src.Rng; s.Invokes = src.Invokes; s.Save = src.Save;
            }
            foreach (var s in specs)
                if (s.Fn == null || s.Fn.IndexOf('.') <= 0) throw new FormatException("probes: a [[probe]] needs fn = \"Type.Method\"");
            return specs;

            bool Bool(string v, string key) =>
                v == "true" || (v == "false" ? false : throw new FormatException($"probes: {key} must be a bool"));

            int Count(string v, string key) =>
                int.TryParse(v, out var n) && n >= 0 ? n : throw new FormatException($"probes: {key} must be a count");

            ulong[] Ids(string first)
            {
                if (first != "[") throw new FormatException("probes: expected an array of ids");
                var ids = new List<ulong>();
                for (var t = Next(); t != "]"; t = Next())
                    if (t != ",") ids.Add(ulong.TryParse(t, out var id) ? id : throw new FormatException("probes: bad id " + t));
                return ids.ToArray();
            }

            ProbeWhen When(string first)
            {
                if (first != "{") throw new FormatException("probes: when must be an inline table");
                var w = new ProbeWhen();
                for (var k = Next(); k != "}"; k = Next())
                {
                    if (k == ",") continue;
                    Expect("=");
                    var v = Next();
                    switch (k)
                    {
                        case "ent": w.Ent = Ids(v); break;
                        case "user": w.User = Ids(v); break;
                        case "prefab": w.Prefab = Str(v).ToLowerInvariant(); break;
                        case "frames": w.Frames = ProbeWhen.Range(Str(v)); break;
                        case "t": w.T = ProbeWhen.Range(Str(v)); break;
                        case "args":
                            if (v != "{") throw new FormatException("probes: when.args must be an inline table");
                            var args = new List<(string, string)>();
                            for (var a = Next(); a != "}"; a = Next())
                            {
                                if (a == ",") continue;
                                Expect("=");
                                args.Add((a.Length > 0 && a[0] == '"' ? a.Substring(1) : a, ProbeWhen.Json(Next(), Next)));
                            }
                            w.Args = args.ToArray();
                            break;
                        default: throw new FormatException("probes: unknown when key " + k);
                    }
                }
                return w;
            }

            string[] Array(string first)
            {
                if (first != "[") throw new FormatException("probes: expected an array of strings");
                var items = new List<string>();
                for (var t = Next(); t != "]"; t = Next())
                {
                    if (t == ",") continue;
                    items.Add(Str(t));
                }
                return items.ToArray();
            }
        }

        /// Strings come back with their leading quote kept, so they can't collide with punctuation.
        private static string Str(string tok) =>
            tok.Length > 0 && tok[0] == '"' ? tok.Substring(1) : throw new FormatException("probes: expected a string, got " + tok);

        private static List<string> Tokenize(string text)
        {
            var tok = new List<string>();
            for (var i = 0; i < text.Length;)
            {
                var c = text[i];
                if (char.IsWhiteSpace(c)) { i++; continue; }
                if (c == '#') { while (i < text.Length && text[i] != '\n') i++; continue; }
                if ("[]{}=,".IndexOf(c) >= 0) { tok.Add(c.ToString()); i++; continue; }
                if (c == '"')
                {
                    var sb = new StringBuilder("\"");
                    for (i++; i < text.Length && text[i] != '"'; i++)
                        sb.Append(text[i] == '\\' && i + 1 < text.Length ? text[++i] : text[i]);
                    if (i++ >= text.Length) throw new FormatException("probes: unterminated string");
                    tok.Add(sb.ToString());
                    continue;
                }
                var start = i;
                while (i < text.Length && (char.IsLetterOrDigit(text[i]) || text[i] == '_' || text[i] == '-' || text[i] == '.')) i++;
                if (i == start) throw new FormatException($"probes: unexpected '{c}'");
                tok.Add(text.Substring(start, i - start));
            }
            return tok;
        }
    }
}

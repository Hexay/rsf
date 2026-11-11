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
        /// Records per wall second, 0 = no cap; past it the second's rest is a `capped` marker.
        public int Cap;
        /// Vector probes (docs/net/PROBES.md § Vectors): `pre`/`post` snapshots of these paths off each
        /// graph node (`this` first), of the `graph` edge paths' entities, and of `statics`.
        public string[] State = Array.Empty<string>();
        public string[] Graph = Array.Empty<string>();
        public string[] Statics = Array.Empty<string>();
        /// Statics whose entities also seed the graph (e.g. RF listeners a broadcaster reaches).
        public string[] Roots = Array.Empty<string>();
        public bool Clock, Rng, Invokes;
        /// Also probe every subclass override, each under its own `Type.Method`.
        public bool Overrides;
        /// Copy the vector keys from an earlier probe's `fn`.
        public string Like;
        public bool IsVector => State.Length > 0 || Statics.Length > 0 || Clock || Rng;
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
                    case "cap": cur.Cap = int.TryParse(v, out var cap) && cap >= 0 ? cap : throw new FormatException("probes: cap must be a count"); break;
                    case "state": cur.State = Array(v); break;
                    case "graph": cur.Graph = Array(v); break;
                    case "statics": cur.Statics = Array(v); break;
                    case "roots": cur.Roots = Array(v); break;
                    case "clock": cur.Clock = Bool(v, "clock"); break;
                    case "rng": cur.Rng = Bool(v, "rng"); break;
                    case "invokes": cur.Invokes = Bool(v, "invokes"); break;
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
                s.State = src.State; s.Graph = src.Graph; s.Statics = src.Statics; s.Roots = src.Roots;
                s.Clock = src.Clock; s.Rng = src.Rng; s.Invokes = src.Invokes;
            }
            foreach (var s in specs)
                if (s.Fn == null || s.Fn.IndexOf('.') <= 0) throw new FormatException("probes: a [[probe]] needs fn = \"Type.Method\"");
            return specs;

            bool Bool(string v, string key) =>
                v == "true" || (v == "false" ? false : throw new FormatException($"probes: {key} must be a bool"));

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
                if ("[]=,".IndexOf(c) >= 0) { tok.Add(c.ToString()); i++; continue; }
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
                while (i < text.Length && (char.IsLetterOrDigit(text[i]) || text[i] == '_' || text[i] == '-')) i++;
                if (i == start) throw new FormatException($"probes: unexpected '{c}'");
                tok.Add(text.Substring(start, i - start));
            }
            return tok;
        }
    }
}

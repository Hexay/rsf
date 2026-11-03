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
                    // ours' keys (rsf-server probe::Spec)
                    case "tags": Array(v); break;
                    case "auto": Bool(v, "auto"); break;
                    default: throw new FormatException("probes: unknown key " + t);
                }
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

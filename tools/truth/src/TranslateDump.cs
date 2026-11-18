using System;
using System.Collections.Generic;
using System.Linq;
using System.Reflection;

namespace Rsf.Truth
{
    /// <summary>
    /// translations.json: `Translate.GetServerTranslation(displayName.token, lang)` of every item
    /// definition for each server language (`Translate.allServerLanguages`, the server's
    /// Assets/Localization/&lt;lang&gt;/engine.json + phrases.json) — what IndustrialStorageAdaptor's
    /// Name sort compares. `{"languages": [...], "items": {lang: {shortname: text}}, "rank": {lang:
    /// {shortname: rank}}}`; a missing translation is left out (GetServerTranslation answers "").
    /// Rust.Localization is not referenced: reflection.
    /// </summary>
    internal static class TranslateDump
    {
        private const BindingFlags Any = BindingFlags.Static | BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic;

        public static void Translations(Out o)
        {
            var t = Type.GetType("Translate, Rust.Localization") ?? throw new Exception("no Translate type");
            var get = t.GetMethod("GetServerTranslation", Any, null, new[] { typeof(string), typeof(string) }, null) ?? throw new Exception("no GetServerTranslation");
            t.GetMethod("InitServerTranslations", Any)?.Invoke(null, null);
            var langs = (t.GetField("allServerLanguages", Any)?.GetValue(null) as List<string>) ?? throw new Exception("no allServerLanguages");
            var tokens = new SortedDictionary<string, string>(StringComparer.Ordinal);
            foreach (var def in ItemManager.itemList)
            {
                var phrase = typeof(ItemDefinition).GetField("displayName", Any)?.GetValue(def);
                if (phrase?.GetType().GetField("token", Any)?.GetValue(phrase) is string tok) tokens[def.shortname] = tok;
            }
            var items = Out.Obj();
            var ranks = Out.Obj();
            var n = 0;
            foreach (var lang in langs)
            {
                var m = new SortedDictionary<string, string>(StringComparer.Ordinal);
                foreach (var (shortname, tok) in tokens.Select(p => (p.Key, p.Value)))
                    if (get.Invoke(null, new object[] { tok, lang }) is string s && s.Length > 0) { m[shortname] = s; n++; }
                items[lang] = m;
                ranks[lang] = Rank(m);
            }
            var root = Out.Obj();
            root["languages"] = langs.ToList();
            root["items"] = items;
            root["rank"] = ranks;
            o.Write("translations.json", root, n);
        }

        private static int Cmp(string a, string b) => string.Compare(a, b, StringComparison.InvariantCultureIgnoreCase);

        /// <summary>Each token's place in its text's InvariantCultureIgnoreCase order (equal texts
        /// share one; "" = 0), so the server compares ranks instead of re-implementing Mono's collation.</summary>
        private static SortedDictionary<string, object> Rank(SortedDictionary<string, string> m)
        {
            var order = m.Keys.ToList();
            order.Sort((a, b) => Cmp(m[a], m[b]));
            var r = Out.Obj();
            var rank = 0;
            string prev = "";
            foreach (var tok in order)
            {
                if (Cmp(prev, m[tok]) != 0) rank++;
                r[tok] = rank;
                prev = m[tok];
            }
            return r;
        }
    }
}

using System;
using System.Collections.Generic;
using Facepunch;
using Rsf.Standin;

/// The console command model Oxide.Rust registers into and plugins read. Running a command is
/// RsfHost's (Commands.cs); vanilla commands stay in Rust and reach plugins only through hooks.
public partial class ConsoleSystem
{
    public static string Run(Option options, string strCommand, params object[] args)
    {
        Bridge.RunConsole(BuildCommand(strCommand, args));
        return "";
    }

    public static string BuildCommand(string strCommand, params object[] args) =>
        args.Length == 0 ? strCommand : strCommand + " " + string.Join(" ", Array.ConvertAll(args, Quote));

    static string Quote(object a) => a?.ToString() is { } s && s.Contains(' ') ? "\"" + s + "\"" : a?.ToString() ?? "";

    public partial struct Option
    {
        public bool IsServer { get; set; }
        public bool IsFromServer { get; set; }
        public Network.Connection Connection { get; set; }
        public string RconName { get; set; }
        public static Option Unrestricted => new Option { IsServer = true, IsFromServer = true };
        public static Option Server => new Option { IsServer = true };
        public Option Quiet() => this;
        public Option FromServer() { var o = this; o.IsFromServer = true; return o; }
        public Option FromConnection(Network.Connection connection) { var o = this; o.Connection = connection; return o; }
        public Option FromRconConnection(int id, string ip, string connectionName) { var o = FromServer(); o.RconName = connectionName; return o; }
    }

    public partial class Arg
    {
        public Option Option { get; set; }
        public Command cmd { get; set; }
        public StringView FullString { get; set; }
        public StringView[] Args { get; set; }
        public string Reply { get; set; }
        public Network.Connection Connection => Option.Connection;
        public bool IsRcon => Option.IsFromServer && Option.Connection == null;
        public bool IsAdmin => IsRcon || (Connection != null && Connection.authLevel > 0);

        /// `[parent.]name args…`; a name without a parent is `global.`.
        public Arg(Option options, string rconCommand) : this(default(Chain))
        {
            Option = options;
            string line = (rconCommand ?? "").Trim();
            int space = line.IndexOf(' ');
            string name = space < 0 ? line : line.Substring(0, space);
            string rest = space < 0 ? "" : line.Substring(space + 1).Trim();
            if (!name.Contains('.')) name = "global." + name;
            cmd = Index.Server.Find(name);
            FullString = rest;
            var parts = Words.Split(rest);
            Args = Array.ConvertAll(parts.ToArray(), s => (StringView)s);
        }

        public void ReplyWith(string strValue) => Reply = strValue;
        public void ReplyWith(object obj) => Reply = obj?.ToString();
        public void ReplyWithObject(object rval) => Reply = rval?.ToString();
        public bool HasArgs(int iMinimum = 1) => Args != null && Args.Length >= iMinimum;
        public string GetString(int iArg, string def = "") => HasArgs(iArg + 1) ? Args[iArg].ToString() : def;
        public StringView GetStringView(int iArg, string def = "") => HasArgs(iArg + 1) ? Args[iArg] : def;
    }

    public partial class Command
    {
        public Command() : this(default(Chain)) { }
        public bool Server => ServerAdmin || ServerUser;
    }

    public static partial class Index
    {
        public static Command[] All { get; set; } = Array.Empty<Command>();

        public static partial class Server
        {
            public static Dictionary<StringView, Command> Dict { get; set; } = new(StringView.ComparerIgnoreCase.Instance);
            public static Dictionary<StringView, Command> GlobalDict { get; set; } = new(StringView.ComparerIgnoreCase.Instance);
            public static Command Find(StringView strName) => Find(strName, true);

            public static Command Find(StringView strName, bool allowGlobalFallback)
            {
                if (Dict.TryGetValue(strName, out var c)) return c;
                return allowGlobalFallback && GlobalDict.TryGetValue(strName, out c) ? c : null;
            }
        }
    }
}

namespace Rsf.Standin
{
    /// Splits a console argument string on spaces, double quotes grouping.
    public static class Words
    {
        public static List<string> Split(string s)
        {
            var list = new List<string>();
            var cur = new System.Text.StringBuilder();
            bool quoted = false, any = false;
            foreach (char c in s)
            {
                if (c == '"') { quoted = !quoted; any = true; continue; }
                if (c == ' ' && !quoted)
                {
                    if (any) list.Add(cur.ToString());
                    cur.Clear();
                    any = false;
                    continue;
                }
                cur.Append(c);
                any = true;
            }
            if (any) list.Add(cur.ToString());
            return list;
        }
    }
}

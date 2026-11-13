using System;
using System.Collections.Generic;
using Rsf.Standin;

namespace Rsf.Standin
{
    public static partial class RsfWorld
    {
        /// A team by id, or a player's (by SteamID): `[id, leader, members…]`, empty for none.
        public static Func<ulong, bool, ulong[]> Team = (_, _) => Array.Empty<ulong>();
    }
}

public partial class RelationshipManager
{
    static readonly Dictionary<ulong, PlayerTeam> rsfTeams = new();

    // Read from the server on every lookup (one proxy per team id); a plugin's edits stay in the proxy.
    static PlayerTeam RsfTeam(ulong key, bool byUser)
    {
        var t = RsfWorld.Team(key, byUser);
        if (t.Length < 2) return null;
        if (!rsfTeams.TryGetValue(t[0], out var team)) rsfTeams[t[0]] = team = (PlayerTeam)Proxy.Create(typeof(PlayerTeam));
        (team.teamID, team.teamLeader) = (t[0], t[1]);
        (team.members ??= new List<ulong>()).Clear();
        team.members.AddRange(t[2..]);
        return team;
    }

    /// OnTeamDisbanded's team: the server has dropped it, so its last proxy (or a new one), memberless.
    public static PlayerTeam RsfDisbanded(ulong id, ulong leader)
    {
        if (!rsfTeams.Remove(id, out var team)) team = (PlayerTeam)Proxy.Create(typeof(PlayerTeam));
        (team.teamID, team.teamLeader) = (id, leader);
        (team.members ??= new List<ulong>()).Clear();
        return team;
    }

    public PlayerTeam FindTeam(ulong TeamID) => RsfTeam(TeamID, false);
    public PlayerTeam FindPlayersTeam(ulong userID) => RsfTeam(userID, true);
}

using System.Collections.Generic;
using System.Globalization;
using Rsf.Standin;

namespace Network
{
    public partial class Connection
    {
        public Connection() : this(default(Chain)) => info = new ClientInfo();
        public string ipaddress { get => _ipaddress; set => _ipaddress = value; }

        /// The client's `setinfo` convars (global.language, …).
        public partial class ClientInfo
        {
            public ClientInfo() : this(default(Chain)) => info = new Dictionary<string, string>();
            public void Set(string k, string v) => info[k] = v;
            public string GetString(string k, string def = "") => info.TryGetValue(k, out var v) ? v : def;
            public float GetFloat(string k, float def = 0f) => float.TryParse(GetString(k, null), NumberStyles.Float, CultureInfo.InvariantCulture, out var f) ? f : def;
            public int GetInt(string k, int def = 0) => int.TryParse(GetString(k, null), NumberStyles.Integer, CultureInfo.InvariantCulture, out var i) ? i : def;
            public bool GetBool(string k, bool def = false) => GetString(k, null) is { } s ? s == "1" || s.Equals("true", System.StringComparison.OrdinalIgnoreCase) : def;
        }
    }

    public partial class Networkable
    {
        public Connection connection { get; set; }

        // The server keeps the entity's groups (proxies have no `sv`): nothing changed here.
        public bool UpdateGroups(UnityEngine.Vector3 position, EntityNetworkRange range) => false;
    }
}

public partial class CommunityEntity
{
    public static CommunityEntity ServerInstance { get; set; }
}

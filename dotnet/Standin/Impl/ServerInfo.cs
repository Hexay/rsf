using Rsf.Standin;

public static partial class World
{
    public static string SaveFileName => Bridge.SaveFileName;
}

namespace Steamworks
{
    /// No Steam game server: the tags (RustCore's OnServerInformationUpdated appends Oxide's) stay here.
    public partial class SteamServer
    {
        public static string GameTags { get => _gametags; set => _gametags = value; }
    }
}

namespace Facepunch
{
    public partial class BuildInfo
    {
        public static BuildInfo Current => _current ??= new BuildInfo(default(Chain))
        {
            Valid = true,
            Build = new BuildDesc(default(Chain)) { Number = Bridge.BuildNumber, Id = Bridge.BuildNumber },
            Scm = new ScmInfo(default(Chain)) { Branch = "main", ChangeId = "" },
        };
    }
}

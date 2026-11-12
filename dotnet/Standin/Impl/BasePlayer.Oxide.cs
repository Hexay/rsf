// Field Oxide's patcher injects into the real Assembly-CSharp (Rust.opj); Oxide.Rust's covalence layer uses it.
public partial class BasePlayer
{
    public Oxide.Core.Libraries.Covalence.IPlayer IPlayer { get; set; }
}

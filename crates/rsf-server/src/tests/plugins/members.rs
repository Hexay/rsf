//! Stand-in members plugins call on the server's entities: a plugin class overriding `Spawn`.

use super::super::harness::Harness;
use super::run;

pub(super) const MEMBERS: &str = r#"
using UnityEngine;

namespace Oxide.Plugins
{
    [Info("RsfMembers", "rsf", "1.0.0")]
    class RsfMembers : RustPlugin
    {
        class Marker : BaseEntity
        {
            public bool spawned;
            public override void Spawn() { spawned = true; base.Spawn(); }
        }

        [ConsoleCommand("rsf.override")]
        void Override(ConsoleSystem.Arg arg)
        {
            var m = new GameObject().AddComponent<Marker>();
            BaseNetworkable n = m;
            n.Spawn();
            arg.ReplyWith(m.spawned.ToString());
        }
    }
}
"#;

/// Vanilla's `Spawn` is virtual: a plugin's override compiles and is what a base call reaches.
pub(super) fn spawn_override(h: &mut Harness) {
    assert_eq!(run(h, "rsf.override").as_deref(), Some("True"));
}

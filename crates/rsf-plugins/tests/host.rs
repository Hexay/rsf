//! Boots the managed host in-process with real Oxide and one plugin of ours. Skips when .NET or
//! the built host is absent (`task plugins:build`); one test per binary, since a process holds
//! one CoreCLR.

use std::path::PathBuf;

use rsf_plugins::{Caller, PluginHost, SOURCE_CLIENT, Settings};

const PLUGIN: &str = r#"
namespace Oxide.Plugins
{
    [Info("RsfProbe", "rsf", "1.0.0")]
    class RsfProbe : RustPlugin
    {
        int joins;

        [ConsoleCommand("rsf.ping")]
        void Ping(ConsoleSystem.Arg arg) => arg.ReplyWith("pong " + joins);

        [ChatCommand("hi")]
        void Hi(BasePlayer player, string command, string[] args) => player.ChatMessage("hello " + player.displayName);

        [ConsoleCommand("rsf.item")]
        void ItemName(ConsoleSystem.Arg arg) => arg.ReplyWith(ItemManager.FindItemDefinition(arg.GetString(0))?.displayName.english ?? "none");

        void OnPlayerConnected(BasePlayer player) => joins++;

        object OnPlayerChat(BasePlayer player, string message, ConVar.Chat.ChatChannel channel) =>
            message == "blocked" ? (object)false : null;
    }
}
"#;

/// A dependency that cannot compile, a dependent sorted before it (looped forever in Oxide's
/// AddDependency) and one that uses its type.
const DEPS: [(&str, &str); 3] = [
    ("BrokenDep", "namespace Oxide.Plugins { [Info(\"BrokenDep\", \"rsf\", \"1.0.0\")] class BrokenDep : RustPlugin { public static int Value = NoSuchMember; } }"),
    ("AaDependent", "// Requires: BrokenDep\nnamespace Oxide.Plugins { [Info(\"AaDependent\", \"rsf\", \"1.0.0\")] class AaDependent : RustPlugin { [PluginReference] Oxide.Core.Plugins.Plugin BrokenDep; } }"),
    ("ZTyped", "// Requires: BrokenDep\nnamespace Oxide.Plugins { [Info(\"ZTyped\", \"rsf\", \"1.0.0\")] class ZTyped : RustPlugin { int v = BrokenDep.Value; } }"),
];

fn host_dir() -> PathBuf {
    std::env::var_os("RSF_PLUGIN_HOST")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../out/plugins/26139947"))
}

#[test]
fn boots_oxide_and_runs_a_plugin() -> Result<(), String> {
    let _ = tracing_subscriber::fmt().with_test_writer().try_init();
    let dir = host_dir();
    if !rsf_plugins::available(&dir) {
        eprintln!("skipped: no .NET runtime or no host in {}", dir.display());
        return Ok(());
    }
    let root = std::env::temp_dir().join(format!("rsf-plugins-host-{}", std::process::id()));
    std::fs::create_dir_all(root.join("plugins")).map_err(|e| e.to_string())?;
    std::fs::write(root.join("plugins/RsfProbe.cs"), PLUGIN).map_err(|e| e.to_string())?;
    for (name, src) in DEPS {
        std::fs::write(root.join(format!("plugins/{name}.cs")), src).map_err(|e| e.to_string())?;
    }
    let booted = std::time::Instant::now();
    let truth = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../out/truth/26139947");
    let info = vec![
        ("server.port".into(), "28015".into()),
        ("rsf.build".into(), "26139947".into()),
        ("rsf.truth".into(), truth.to_string_lossy().into_owned()),
    ];
    let s = Settings { root: root.clone(), host_dir: dir, server_name: "test".into(), info };
    let (mut host, _) = match PluginHost::start(&s) {
        // out/ is shared between worktrees: a host built from another branch's ABI is not ours to test.
        Err(e) if e.contains("ABI") => {
            eprintln!("skipped: {e} (rebuild: task plugins:build)");
            return Ok(());
        }
        r => r?,
    };
    assert!(booted.elapsed().as_secs() < 60, "plugin boot took {:?}", booted.elapsed());
    host.server_initialized();

    let alice = Caller { user_id: 76561198000000001, user_name: "alice", auth_level: 0, source: SOURCE_CLIENT };
    host.player_connected(&alice, "127.0.0.1:5000");
    let fx = host.console("rsf.ping", &Caller::SERVER).ok_or("rsf.ping not handled")?;
    assert_eq!(fx.replies, vec!["pong 1".to_string()]);
    assert!(host.console("no.such.command", &Caller::SERVER).is_none());
    if truth.join("items.json").is_file() {
        let fx = host.console("rsf.item autoturret", &Caller::SERVER).ok_or("rsf.item not handled")?;
        assert_eq!(fx.replies, vec!["Auto Turret".to_string()]);
    }

    let fx = host.chat("/hi", &alice, 0).ok_or("chat command not taken")?;
    assert_eq!(fx.chat, vec![(alice.user_id, "hello alice".to_string())]);
    assert!(host.chat("blocked", &alice, 0).is_some(), "OnPlayerChat returned false");
    assert!(host.chat("hello world", &alice, 0).is_none(), "plain chat goes through");

    let report = host.report().ok_or("no report")?;
    assert!(report.contains(r#""name":"RsfProbe""#), "{report}");
    assert!(report.contains(r#""AaDependent":"Missing dependencies: BrokenDep""#), "{report}");
    // the plugin's own compile errors follow the missing-dependency line
    assert!(report.contains(r#""ZTyped":"Failed to compile: Missing dependencies: BrokenDep\n"#), "{report}");
    assert!(!report.contains(r#""name":"BrokenDep""#), "{report}");
    host.player_disconnected(&alice, "Disconnected");
    host.shutdown();
    let log = std::fs::read_dir(root.join("logs")).map_err(|e| e.to_string())?.flatten();
    let log: String = log.filter_map(|e| std::fs::read_to_string(e.path()).ok()).collect();
    assert_eq!(log.matches("Error while compiling BrokenDep").count(), 1, "a failed source compiles once");
    let _ = std::fs::remove_dir_all(root);
    Ok(())
}
